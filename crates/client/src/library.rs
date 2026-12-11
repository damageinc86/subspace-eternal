//! The library of building blocks zones are made of (owner, 2026-12-02):
//! maps, ship settings, game modes and zone crates. Built-in pieces are
//! compiled in; files next to the program add to them or replace them by
//! name:
//! - `library/maps/NAME.lvl`
//! - `library/ships/NAME.conf`
//! - `library/modes/NAME.mode`
//! - `library/packs/NAME/` (a picture pack: `pack.txt` and its pictures)
//!   or `library/packs/NAME.lvz` (a Continuum `.lvz`, read in as a pack)
//! - `crates/NAME.crate` (the zone crates, including saved lineups)
//!
//! Bot sets stay in `bots/` (see `bot_files`).

use std::collections::BTreeMap;
use std::path::Path;

/// The built-in game modes, in the order the Game mode editor lists them.
pub const BUILTIN_MODES: [&str; 6] = [
    "none",
    "vie-flags",
    "warzone",
    "vie-turf",
    "trench-turf",
    "sniper-1996",
];

#[derive(Clone, Debug, Default)]
pub struct Library {
    pub maps: BTreeMap<String, Vec<u8>>,
    pub ships: BTreeMap<String, String>,
    pub modes: BTreeMap<String, String>,
    /// File name (without `.crate`) -> crate text.
    pub crates: BTreeMap<String, String>,
    /// File name (without `.crate`) -> a zone of several arenas (a zip,
    /// `zonecrate::read_zone`).
    pub zone_files: BTreeMap<String, Vec<u8>>,
    /// Zones taken off the Local Zones list (`crates/removed.txt`); their
    /// files stay.
    pub removed: std::collections::BTreeSet<String>,
    /// Picture packs game modes show on the screen.
    pub packs: BTreeMap<String, PackFiles>,
}

/// A picture pack and its picture files (file name -> bytes).
#[derive(Clone, Debug, Default)]
pub struct PackFiles {
    pub pack: modes::pack::Pack,
    pub files: BTreeMap<String, Vec<u8>>,
}

/// The zones taken off the Local Zones list ("Remove Zone", owner
/// 2026-12-09): `crates/removed.txt` under `dir`, one zone file name per
/// line (lowercase). Their `.crate` files stay where they are.
pub fn removed_zones(dir: &Path) -> std::collections::BTreeSet<String> {
    std::fs::read_to_string(dir.join("crates").join("removed.txt"))
        .unwrap_or_default()
        .lines()
        .map(|l| l.trim().to_lowercase())
        .filter(|l| !l.is_empty() && !l.starts_with(';'))
        .collect()
}

/// Take zone file `key` off the list (`removed`), or put it back.
pub fn set_removed(dir: &Path, key: &str, removed: bool) -> Result<(), String> {
    let mut all = removed_zones(dir);
    let key = key.trim().to_lowercase();
    if removed {
        all.insert(key);
    } else {
        all.remove(&key);
    }
    let mut text = String::from("; Zones taken off the Local Zones list (their files stay).\n");
    for k in &all {
        text += k;
        text += "\n";
    }
    let crates = dir.join("crates");
    std::fs::create_dir_all(&crates)
        .and_then(|()| std::fs::write(crates.join("removed.txt"), text))
        .map_err(|e| format!("Couldn't save the zone list: {e}"))
}

/// The Trench Wars timer pack that comes with the game (read in from the
/// zone's `cntrtimer.lvz`).
fn builtin_trench_pack() -> PackFiles {
    macro_rules! files {
        ($($f:literal),*) => {
            [$(($f, &include_bytes!(concat!("../../../assets/packs/trench/", $f))[..])),*]
        };
    }
    let files = files!(
        "0w.png",
        "1w.png",
        "2w.png",
        "3w.png",
        "4w.png",
        "5w.png",
        "6w.png",
        "7w.png",
        "8w.png",
        "9w.png",
        "arrowalb.png",
        "arrowalr.png",
        "arrowaly.png",
        "arrowarb.png",
        "arrowarr.png",
        "arrowary.png",
        "arrowlb.png",
        "arrowlr.png",
        "arrowly.png",
        "arrowrb.png",
        "arrowrr.png",
        "arrowry.png",
        "colonw.png",
        "defeat_new.png",
        "startingsoon.png",
        "victory_new.png"
    );
    PackFiles {
        pack: modes::pack::parse_pack(include_str!("../../../assets/packs/trench/pack.txt"))
            .expect("built-in pack is valid"),
        files: files
            .iter()
            .map(|(n, b)| (n.to_string(), b.to_vec()))
            .collect(),
    }
}

/// A pack folder: `pack.txt` and the pictures it names.
fn read_pack_folder(dir: &Path) -> Result<PackFiles, String> {
    let text =
        std::fs::read_to_string(dir.join("pack.txt")).map_err(|e| format!("pack.txt: {e}"))?;
    let pack = modes::pack::parse_pack(&text).map_err(|e| format!("pack.txt {e}"))?;
    let mut files = BTreeMap::new();
    for name in pack.pictures() {
        // A missing picture is skipped when drawing (with a notice then).
        if let Ok(b) = std::fs::read(dir.join(name)) {
            files.insert(name.to_owned(), b);
        }
    }
    Ok(PackFiles { pack, files })
}

impl Library {
    /// The pieces that come with the game.
    pub fn builtin() -> Library {
        let mut l = Library::default();
        l.maps.insert(
            "svs".into(),
            include_bytes!("../../../assets/maps/svs.lvl").to_vec(),
        );
        l.maps.insert(
            "trench".into(),
            include_bytes!("../../../assets/maps/trench.lvl").to_vec(),
        );
        l.ships.insert(
            "svs".into(),
            include_str!("../../../assets/ships/svs.conf").into(),
        );
        l.ships.insert(
            "trench".into(),
            include_str!("../../../assets/ships/trench.conf").into(),
        );
        l.modes.insert(
            "none".into(),
            include_str!("../../../assets/modes/none.mode").into(),
        );
        l.modes.insert(
            "trench-turf".into(),
            include_str!("../../../assets/modes/trench-turf.mode").into(),
        );
        for (key, text) in [
            (
                "vie-flags",
                include_str!("../../../assets/modes/vie-flags.mode"),
            ),
            (
                "warzone",
                include_str!("../../../assets/modes/warzone.mode"),
            ),
            (
                "vie-turf",
                include_str!("../../../assets/modes/vie-turf.mode"),
            ),
        ] {
            l.modes.insert(key.into(), text.into());
        }
        l.crates.insert(
            "svs".into(),
            include_str!("../../../assets/crates/svs.crate").into(),
        );
        l.crates.insert(
            "trench".into(),
            include_str!("../../../assets/crates/trench.crate").into(),
        );
        l.ships.insert(
            "sniper".into(),
            include_str!("../../../assets/ships/sniper.conf").into(),
        );
        l.modes.insert(
            "sniper-1996".into(),
            include_str!("../../../assets/modes/sniper-1996.mode").into(),
        );
        l.crates.insert(
            "sniper-1996".into(),
            include_str!("../../../assets/crates/sniper-1996.crate").into(),
        );
        l.packs.insert("trench".into(), builtin_trench_pack());
        l
    }

    /// Built-ins plus the files next to the program (messages for files
    /// that can't be read).
    pub fn load() -> (Library, Vec<String>) {
        Library::load_from(&crate::bot_files::program_dir())
    }

    /// Built-ins plus the files under `dir`. The first time, a saved
    /// lineup in the old `zones/local-svs.txt` moves into the SVS crate.
    pub fn load_from(dir: &Path) -> (Library, Vec<String>) {
        let mut l = Library::builtin();
        let mut msgs = Vec::new();
        let mut each = |sub: &str, ext: &str, f: &mut dyn FnMut(String, Vec<u8>)| {
            let Ok(rd) = std::fs::read_dir(dir.join(sub)) else {
                return;
            };
            let mut files: Vec<_> = rd.flatten().map(|e| e.path()).collect();
            files.sort();
            for p in files {
                if !p.extension().is_some_and(|x| x.eq_ignore_ascii_case(ext)) {
                    continue;
                }
                let name = p
                    .file_stem()
                    .map(|s| s.to_string_lossy().to_lowercase())
                    .unwrap_or_default();
                match std::fs::read(&p) {
                    Ok(bytes) => f(name, bytes),
                    Err(e) => msgs.push(format!("{}: can't be read ({e})", p.display())),
                }
            }
        };
        let text = |b: Vec<u8>| String::from_utf8_lossy(&b).into_owned();
        each("library/maps", "lvl", &mut |n, b| {
            l.maps.insert(n, b);
        });
        each("library/ships", "conf", &mut |n, b| {
            l.ships.insert(n, text(b));
        });
        each("library/modes", "mode", &mut |n, b| {
            l.modes.insert(n, text(b));
        });
        each("crates", "crate", &mut |n, b| {
            if crate::zonecrate::is_zip(&b) {
                l.zone_files.insert(n, b);
            } else {
                l.crates.insert(n, text(b));
            }
        });
        l.removed = removed_zones(dir);
        // Picture packs: folders, and .lvz files read in.
        let mut pack_msgs = Vec::new();
        if let Ok(rd) = std::fs::read_dir(dir.join("library/packs")) {
            let mut entries: Vec<_> = rd.flatten().map(|e| e.path()).collect();
            entries.sort();
            for p in entries {
                let name = p
                    .file_stem()
                    .map(|s| s.to_string_lossy().to_lowercase())
                    .unwrap_or_default();
                let read = if p.is_dir() {
                    read_pack_folder(&p)
                } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("lvz")) {
                    std::fs::read(&p)
                        .map_err(|e| e.to_string())
                        .and_then(|b| crate::lvz::import(&b))
                        .map(|i| {
                            if i.map_objects_skipped > 0 {
                                pack_msgs.push(format!(
                                    "{}: {} map pictures left out (maps will carry those).",
                                    p.display(),
                                    i.map_objects_skipped
                                ));
                            }
                            PackFiles {
                                pack: i.pack,
                                files: i.files.into_iter().collect(),
                            }
                        })
                } else {
                    continue;
                };
                match read {
                    Ok(pack) => {
                        l.packs.insert(name, pack);
                    }
                    Err(e) => pack_msgs.push(format!("{}: can't be read ({e})", p.display())),
                }
            }
        }
        msgs.extend(pack_msgs);
        // The old zone file (before crates): its lineup goes into the SVS
        // crate once, saved as crates/svs.crate.
        let old = dir.join("zones").join("local-svs.txt");
        let new = dir.join("crates").join("svs.crate");
        if !new.exists() {
            if let Ok(lineup) = std::fs::read_to_string(&old) {
                if let Ok(mut c) = crate::zonecrate::parse(&l.crates["svs"]) {
                    c.lineup = Some(lineup.trim_start_matches('\u{feff}').to_owned());
                    let text = crate::zonecrate::write(&c);
                    let _ = std::fs::create_dir_all(dir.join("crates"));
                    match std::fs::write(&new, &text) {
                        Ok(()) => {
                            msgs.push("Your SVS zone's bots moved into crates/svs.crate.".into())
                        }
                        Err(e) => msgs.push(format!("Can't save crates/svs.crate: {e}")),
                    }
                    l.crates.insert("svs".into(), text);
                }
            }
        }
        (l, msgs)
    }

    /// A picture pack by name.
    pub fn pack(&self, name: &str) -> Result<&PackFiles, String> {
        self.packs
            .get(name)
            .ok_or_else(|| format!("picture pack \"{name}\" is missing"))
    }

    /// A game mode by name.
    pub fn mode(&self, name: &str) -> Result<modes::Mode, String> {
        let text = self
            .modes
            .get(name)
            .ok_or_else(|| format!("game mode \"{name}\" is missing"))?;
        modes::parse(text).map_err(|e| format!("game mode \"{name}\": {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("ssr-library-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn builtin_library_has_svs_and_trench() {
        let l = Library::builtin();
        for k in ["svs", "trench"] {
            assert!(
                l.maps.contains_key(k) && l.ships.contains_key(k) && l.crates.contains_key(k),
                "{k}"
            );
        }
        assert!(l.mode("none").is_ok() && l.mode("trench-turf").is_ok());
    }

    #[test]
    fn builtin_modes_in_editor_order() {
        let l = Library::builtin();
        let names: Vec<String> = BUILTIN_MODES
            .iter()
            .map(|k| l.mode(k).unwrap().name)
            .collect();
        assert_eq!(
            names,
            [
                "Free play",
                "Standard VIE flag game",
                "Warzone",
                "VIE turf",
                "Trench Wars turf",
                "Sniper 1996"
            ]
        );
    }

    #[test]
    fn files_next_to_the_program_add_and_replace() {
        let d = temp_dir("add");
        std::fs::create_dir_all(d.join("library/modes")).unwrap();
        std::fs::write(
            d.join("library/modes/Quick.mode"),
            "kind = turf\nhold time = 20\n",
        )
        .unwrap();
        std::fs::create_dir_all(d.join("crates")).unwrap();
        std::fs::write(
            d.join("crates/mine.crate"),
            "name = Mine\nmap = trench\nships = svs\nmode = quick\n",
        )
        .unwrap();
        let (l, msgs) = Library::load_from(&d);
        assert!(msgs.is_empty(), "{msgs:?}");
        assert!(l.mode("quick").is_ok(), "names are lower-cased");
        assert!(l.crates.contains_key("mine") && l.crates.contains_key("trench"));
    }

    #[test]
    fn old_svs_zone_file_is_migrated() {
        let d = temp_dir("migrate");
        std::fs::create_dir_all(d.join("zones")).unwrap();
        let old = "Teams=own\nDeploy=on\nBot=Ghost, Warbird, 0, Normal, Duelist\nAdmin=Pal\n";
        std::fs::write(d.join("zones/local-svs.txt"), old).unwrap();
        let (l, msgs) = Library::load_from(&d);
        assert!(msgs.iter().any(|m| m.contains("svs.crate")), "{msgs:?}");
        let c = crate::zonecrate::parse(&l.crates["svs"]).unwrap();
        assert_eq!(c.name, "Local test zone (SVS)");
        assert_eq!(c.lineup.as_deref(), Some(old));
        assert!(d.join("crates/svs.crate").exists());
        // Only once: a second start leaves the crate alone.
        std::fs::write(d.join("zones/local-svs.txt"), "Teams=one\n").unwrap();
        let (l, _) = Library::load_from(&d);
        let c = crate::zonecrate::parse(&l.crates["svs"]).unwrap();
        assert_eq!(c.lineup.as_deref(), Some(old));
    }

    #[test]
    fn packs_load_from_folders_and_lvz() {
        let d = temp_dir("packs");
        let packs = d.join("library/packs");
        std::fs::create_dir_all(packs.join("a")).unwrap();
        std::fs::write(
            packs.join("a/pack.txt"),
            "1 p.png centre 0 energy 4 1 1 100 5 0\n",
        )
        .unwrap();
        std::fs::write(packs.join("a/p.png"), b"png").unwrap();
        std::fs::write(
            packs.join("b.lvz"),
            include_bytes!("../../../assets/packs/trench-source/cntrtimer.lvz"),
        )
        .unwrap();
        std::fs::write(packs.join("c.lvz"), b"junk").unwrap();
        let (l, msgs) = Library::load_from(&d);
        let a = l.pack("a").unwrap();
        assert_eq!(a.pack.objects.len(), 1);
        assert_eq!(a.files["p.png"], b"png");
        assert_eq!(l.pack("b").unwrap().pack.objects.len(), 88);
        assert!(l.pack("trench").is_ok(), "built-in");
        assert!(l.pack("c").is_err());
        assert_eq!(msgs.len(), 1, "{msgs:?}");
        assert!(
            msgs[0].contains("c.lvz") && msgs[0].contains("can't be read"),
            "{msgs:?}"
        );
    }

    #[test]
    fn removed_zones_are_remembered_and_put_back() {
        let d = std::env::temp_dir().join(format!("ssr-removed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        assert!(removed_zones(&d).is_empty());
        set_removed(&d, "My Zone", true).unwrap();
        set_removed(&d, "other", true).unwrap();
        let (lib, _) = Library::load_from(&d);
        assert_eq!(lib.removed.iter().collect::<Vec<_>>(), ["my zone", "other"]);
        set_removed(&d, "my zone", false).unwrap();
        assert_eq!(removed_zones(&d).into_iter().collect::<Vec<_>>(), ["other"]);
    }
}
