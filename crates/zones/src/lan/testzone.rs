//! A game folder with zones in it, as a host who built them all himself has
//! one (for tests).

use crate::arena_builder::pack::{self, ArenaPack};
use crate::zonecrate::{write_zone, ArenaSource, ZoneArena};
use modes::baseduel::{self, BaseDuelRules, GraphicSlot};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const BDEG: &[u8] = include_bytes!("../../../../testdata/bdeg/bdeg.lvl");
pub const PICTURE: &[u8] = include_bytes!("../../../../assets/packs/trench/0w.png");

/// An empty folder of its own.
pub fn folder(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sse-files-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

pub fn put(base: &Path, path: &str, bytes: &[u8]) {
    let at = base.join(path);
    std::fs::create_dir_all(at.parent().unwrap()).unwrap();
    std::fs::write(at, bytes).unwrap();
}

/// All files below `base` (but the downloads' own list).
pub fn tree(base: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(base: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(base, &p, out);
            } else {
                let name = p.strip_prefix(base).unwrap().to_string_lossy();
                out.insert(name.replace('\\', "/"), std::fs::read(&p).unwrap());
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(base, base, &mut out);
    out.retain(|p, _| !p.starts_with("lan-downloads/") && p != "crates/removed.txt");
    out
}

/// SVS's settings, everybody starting in the middle, as Base Duel zones have
/// it.
pub fn conf(note: &str) -> String {
    let svs = include_str!("../../../../assets/ships/svs.conf");
    let middle = svs
        .replace("Team0-X=0", "Team0-X=512")
        .replace("Team0-Y=0", "Team0-Y=512")
        .replace("Team0-Radius=0", "Team0-Radius=5");
    format!("; {note}\n{middle}")
}

fn duel_mode() -> String {
    let map = sim::map::TileMap::from_lvl(BDEG).unwrap();
    let rules = BaseDuelRules {
        map: "bdeg.lvl".into(),
        map_size: BDEG.len() as u64,
        map_check: baseduel::crc32(BDEG),
        bases: modes::bdscan::scan(&map).bases,
        map_folder: Some("bd".into()),
        settings_folder: Some("pub".into()),
        settings_file: Some("pub.conf".into()),
    };
    let text = baseduel::mode_text("My Duel", &rules);
    let won = [(GraphicSlot::MatchVictory, "red/won.png".to_owned())];
    modes::set_extended(&text, None, &won)
}

/// `Warzone Night`: a Base Duel, a turf arena with pictures of its own, both
/// from one settings file, and the built-in SVS. Paths as an older game
/// wrote them: of the host's whole computer.
pub fn build(base: &Path) {
    let mode = include_str!("../../../../assets/modes/trench-turf.mode")
        .replace("Trench Wars turf", "Night Turf")
        .replace("graphics = trench", "graphics = night");
    let turf = modes::set_extended(
        &mode,
        Some("bd/tw.lvl"),
        &[(GraphicSlot::FlagClaimed, "red/flag.png".to_owned())],
    );
    let trench = include_bytes!("../../../../assets/maps/trench.lvl");
    put(base, "conf/pub/pub.conf", conf("Dave's").as_bytes());
    put(base, "maps/bd/bdeg.lvl", BDEG);
    put(base, "maps/bd/tw.lvl", trench);
    put(base, "library/modes/My Duel.mode", duel_mode().as_bytes());
    put(base, "library/modes/Night Turf.mode", turf.as_bytes());
    put(base, "extended graphics/red/won.png", PICTURE);
    put(base, "extended graphics/red/flag.png", PICTURE);
    let built_in = &crate::library::Library::builtin().packs["trench"];
    let txt = modes::pack::write_pack(&built_in.pack);
    put(base, "library/packs/night/pack.txt", txt.as_bytes());
    for (f, b) in &built_in.files {
        put(base, &format!("library/packs/night/{f}"), b);
    }
    let from = |mode: &str, map: &str| {
        [
            r"C:\Users\Dave Smith\Games\subspace\conf\pub\pub.conf".to_owned(),
            map.to_owned(),
            format!(r"C:\Users\Dave Smith\Games\subspace\library\modes\{mode}.mode"),
        ]
    };
    let picture = |n: &str| BTreeMap::from([(n.to_owned(), PICTURE.to_vec())]);
    let duel = ArenaPack {
        number: String::new(),
        name: "My Duel".into(),
        settings_name: "pub.conf".into(),
        settings: conf("Dave's"),
        map_name: "bdeg.lvl".into(),
        map: BDEG.to_vec(),
        mode_name: "My Duel.mode".into(),
        mode: duel_mode(),
        graphics: None,
        from: from("My Duel", "bd/bdeg.lvl"),
        extended: picture("red/won.png"),
        assignments: Some(vec![(GraphicSlot::MatchVictory, "red/won.png".into())]),
        crowns: false,
    };
    let mut files = built_in.files.clone();
    files.insert("pack.txt".into(), txt.into_bytes());
    let turf = ArenaPack {
        name: "Night Turf".into(),
        map_name: "tw.lvl".into(),
        map: trench.to_vec(),
        mode_name: "Night Turf.mode".into(),
        mode: turf,
        graphics: Some(("night".into(), files)),
        from: from("Night Turf", "bd/tw.lvl"),
        extended: picture("red/flag.png"),
        // As older packs: the graphics hang on the map's folder.
        assignments: None,
        crowns: false,
        ..duel.clone()
    };
    let mut arenas = Vec::new();
    for p in [duel, turf] {
        let bytes = pack::encode(&p);
        put(base, &format!("arenas/{0}/{0}.arena", p.name), &bytes);
        arenas.push(ZoneArena {
            name: crate::zonecrate::arena_name(&p.name),
            source: ArenaSource::Pack(bytes),
            copy_of: None,
        });
    }
    arenas.push(ZoneArena {
        name: "svs".into(),
        source: ArenaSource::Builtin("svs".into()),
        copy_of: None,
    });
    let zone = write_zone("Warzone Night", &arenas);
    put(base, "crates/Warzone Night.crate", &zone);
}

/// The host's files as a beacon shares them.
pub fn shared(base: &Path) -> Vec<server::SharedFile> {
    let (files, notes) = super::files::collect(base, "warzone night").unwrap();
    assert_eq!(notes, [""; 0]);
    files
}

/// `Wasps`: one arena, Killer Wasp on its built-in map, won by two rounds.
pub fn build_wasp(base: &Path) {
    let map = include_bytes!("../../../../assets/maps/killer-wasp.lvl");
    let conf = include_str!("../../../../assets/ships/killer-wasp.conf");
    let rules = modes::wasp::rules::WaspRules {
        map: "killer-wasp.lvl".into(),
        map_size: map.len() as u64,
        map_check: baseduel::crc32(map),
        rounds: 2,
        ..Default::default()
    };
    let p = ArenaPack {
        crowns: false,
        number: String::new(),
        name: "Wasps".into(),
        settings_name: "killer-wasp.conf".into(),
        settings: conf.into(),
        map_name: "killer-wasp.lvl".into(),
        map: map.to_vec(),
        mode_name: "Wasps.mode".into(),
        mode: modes::wasp::rules::mode_text("Wasps", &rules),
        graphics: None,
        from: Default::default(),
        extended: BTreeMap::new(),
        assignments: None,
    };
    let arenas = [ZoneArena {
        name: "wasps".into(),
        source: ArenaSource::Pack(pack::encode(&p)),
        copy_of: None,
    }];
    put(base, "crates/Wasps.crate", &write_zone("Wasps", &arenas));
}

pub fn shared_wasp(base: &Path) -> Vec<server::SharedFile> {
    super::files::collect(base, "wasps").unwrap().0
}

/// `Duels`: one arena, Team versus 1v1 without bots, two matches at once.
pub fn build_duels(base: &Path) {
    let map = include_bytes!("../../../../assets/maps/versus.lvl");
    let rules = modes::versus::VersusRules {
        map: "versus.lvl".into(),
        map_size: map.len() as u64,
        map_check: baseduel::crc32(map),
        size: 1,
        bots: false,
        matches: 2,
        ..Default::default()
    };
    let p = ArenaPack {
        crowns: false,
        number: String::new(),
        name: "Duels".into(),
        settings_name: "versus.conf".into(),
        settings: include_str!("../../../../assets/ships/versus.conf").into(),
        map_name: "versus.lvl".into(),
        map: map.to_vec(),
        mode_name: "Duels.mode".into(),
        mode: modes::versus_rules::mode_text("Duels", &rules),
        graphics: None,
        from: Default::default(),
        extended: BTreeMap::new(),
        assignments: None,
    };
    let arenas = [ZoneArena {
        name: "duels".into(),
        source: ArenaSource::Pack(pack::encode(&p)),
        copy_of: None,
    }];
    put(base, "crates/Duels.crate", &write_zone("Duels", &arenas));
}

/// `Crown`: one arena, King of the Hill.
pub fn build_king(base: &Path) {
    let p = ArenaPack {
        crowns: false,
        number: String::new(),
        name: "Crown".into(),
        settings_name: "versus.conf".into(),
        settings: include_str!("../../../../assets/ships/versus.conf").into(),
        map_name: "versus.lvl".into(),
        map: include_bytes!("../../../../assets/maps/versus.lvl").to_vec(),
        mode_name: "king.mode".into(),
        mode: include_str!("../../../../assets/modes/king.mode").into(),
        graphics: None,
        from: Default::default(),
        extended: BTreeMap::new(),
        assignments: None,
    };
    let arenas = [ZoneArena {
        name: "crown".into(),
        source: ArenaSource::Pack(pack::encode(&p)),
        copy_of: None,
    }];
    put(base, "crates/Crown.crate", &write_zone("Crown", &arenas));
}
