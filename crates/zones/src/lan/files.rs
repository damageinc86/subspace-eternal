//! The files a zone was built from (owner, 2026-12-23: who joins gets the
//! host's own folders and files), and which files a game takes from another
//! computer at all.

use crate::arena_builder::pack::{self, ArenaPack};
use crate::arena_builder::zip;
use crate::library::Library;
use crate::zonecrate;
use server::SharedFile;
use std::collections::BTreeSet;
use std::path::Path;

/// Most a zone may be: bytes of one file, of all, and files.
pub const MOST_FILE: usize = 64 << 20;
pub const MOST_ALL: usize = zip::MOST_BYTES;
pub const MOST_FILES: usize = zip::MOST_FILES;
/// Largest picture, and all of an arena's together, in pixels.
const MOST_PIXELS: u64 = 64_000_000;
const MOST_PIXELS_ALL: u64 = 256_000_000;
/// Most arenas in one zone.
const MOST_ARENAS: usize = 200;

/// The folder name of the game's own maps and settings.
const BUILT_IN: &str = "Built-in";

/// Whether Windows can have a file or folder called this.
fn good_name(name: &str, most: usize) -> bool {
    let stem = name.split('.').next().unwrap_or("").trim_end();
    !name.is_empty()
        && name.len() <= most
        && !name.contains(['<', '>', ':', '"', '/', '\\', '|', '?', '*'])
        && !name.chars().any(char::is_control)
        && name.trim() == name
        && !name.ends_with('.')
        && !crate::mode_editor::files::windows_device(stem)
}

/// Whether `path` (below the game folder, with `/`) is a place a zone's file
/// may go to: only the folders zones are built from.
pub fn check_path(path: &str) -> Result<(), String> {
    check_place(path, net::msg::MAX_PATH, 160)
}

/// The same with room for the host's name behind the file's.
pub fn check_placed(path: &str) -> Result<(), String> {
    check_place(path, 2 * net::msg::MAX_PATH, 220)
}

fn check_place(path: &str, most: usize, most_name: usize) -> Result<(), String> {
    let bad = || format!("the file \"{}\" has no place here", path.escape_debug());
    let parts: Vec<&str> = path.split('/').collect();
    if path.len() > most || !parts.iter().all(|p| good_name(p, most_name)) {
        return Err(bad());
    }
    let file = parts.last().ok_or_else(bad)?;
    let end = file.rsplit_once('.').ok_or_else(bad)?.1.to_lowercase();
    let folders = &parts[..parts.len() - 1];
    let ok = match folders {
        ["crates"] => end == "crate",
        ["arenas", _] => end == "arena",
        ["conf", _] => end == "conf",
        ["maps", _] => end == "lvl",
        ["library", "modes"] => end == "mode",
        ["library", "maps"] => end == "lvl",
        ["library", "ships"] => end == "conf",
        ["library", "packs"] => end == "lvz",
        ["library", "packs", _] => *file == "pack.txt" || end == "png" || end == "bmp",
        ["extended graphics", _] => end == "png",
        _ => false,
    };
    if ok {
        Ok(())
    } else {
        Err(bad())
    }
}

/// A picture's pixels. None: it can't be read (and isn't drawn).
fn pixels(bytes: &[u8]) -> Option<u64> {
    let r = image::ImageReader::new(std::io::Cursor::new(bytes));
    let (w, h) = r.with_guessed_format().ok()?.into_dimensions().ok()?;
    Some(u64::from(w) * u64::from(h))
}

/// Too large ones would take all the memory.
fn check_pixels<'a>(all: impl Iterator<Item = (&'a str, &'a [u8])>) -> Result<(), String> {
    let mut sum = 0u64;
    for (name, bytes) in all {
        let n = pixels(bytes).unwrap_or(0);
        sum = sum.saturating_add(n);
        if n > MOST_PIXELS || sum > MOST_PIXELS_ALL {
            return Err(format!("the picture {name} is too large"));
        }
    }
    Ok(())
}

/// A map, and the tileset in it.
fn check_map(bytes: &[u8]) -> Result<(), String> {
    sim::map::TileMap::from_lvl(bytes).map_err(|_| "the map can't be read")?;
    let tileset = Some(("tileset", bytes)).filter(|t| t.1.starts_with(b"BM"));
    check_pixels(tileset.into_iter())
}

/// Every arena of a zone, also those only met with `?go`.
fn check_zone(bytes: &[u8]) -> Result<(), String> {
    let zone = zonecrate::read_zone(bytes)?;
    if zone.arenas.len() > MOST_ARENAS {
        return Err(format!("it has more than {MOST_ARENAS} arenas"));
    }
    for a in &zone.arenas {
        if let zonecrate::ArenaSource::Pack(b) = &a.source {
            check_pack(b).map_err(|e| format!("arena \"{}\": {e}", a.name))?;
        }
    }
    Ok(())
}

/// Whether the game can read this file as what its name says.
pub fn check_contents(path: &str, bytes: &[u8]) -> Result<(), String> {
    let text = || String::from_utf8_lossy(bytes).into_owned();
    let end = path.rsplit('.').next().unwrap_or("").to_lowercase();
    let r = match end.as_str() {
        "crate" if zonecrate::is_zip(bytes) => check_zone(bytes),
        "crate" => zonecrate::parse(&text()).map(|_| ()),
        "arena" => check_pack(bytes),
        "lvl" => check_map(bytes),
        "mode" => modes::parse(&text()).map(|_| ()),
        "txt" => modes::pack::parse_pack(&text()).map(|_| ()),
        "lvz" => crate::lvz::import(bytes)
            .and_then(|i| check_pixels(i.files.iter().map(|(n, b)| (&n[..], &b[..])))),
        "png" | "bmp" if pixels(bytes).is_none() => Err("the picture can't be read".into()),
        "png" | "bmp" => check_pixels(std::iter::once((path, bytes))),
        "conf" => Ok(()),
        _ => Err("this kind of file isn't known".into()),
    };
    r.map_err(|e| format!("{path}: {e}"))
}

fn check_pack(bytes: &[u8]) -> Result<(), String> {
    let p = pack::read_bytes(bytes)?;
    let own = p.graphics.iter().flat_map(|(_, files)| files);
    check_pixels(own.chain(&p.extended).map(|(n, b)| (&n[..], &b[..])))?;
    check_map(&p.map)?;
    crate::arena_builder::start_from_bytes(bytes, None).map(|_| ())
}

/// How many, how large, where to: known before anything is sent.
pub fn check_list<'a>(files: impl Iterator<Item = (&'a str, usize)>) -> Result<(), String> {
    let (mut all, mut n) = (0usize, 0);
    let mut seen = BTreeSet::new();
    for (path, size) in files {
        check_path(path)?;
        if n == 0 && !path.starts_with("crates/") {
            return Err("the zone's crate is missing".into());
        }
        if !seen.insert(path.to_lowercase()) {
            return Err(format!("the file {path} is there twice"));
        }
        if size > MOST_FILE {
            return Err(format!("{path} is larger than {} MB", MOST_FILE >> 20));
        }
        n += 1;
        all = all.saturating_add(size);
    }
    if n > MOST_FILES {
        return Err(format!("the zone has more than {MOST_FILES} files"));
    }
    if all > MOST_ALL {
        return Err(format!("the zone is larger than {} MB", MOST_ALL >> 20));
    }
    Ok(())
}

/// A pack's `from settings` or `from mode` below the game folder, whoever's
/// computer it was: `conf/pub/pub.conf`, `library/modes/my warzone.mode`.
/// Built-in ones stay as they are; of any other place only the last folder
/// is told.
pub fn below_game_folder(from: &str) -> String {
    if from.ends_with(" (built in)") {
        return from.to_owned();
    }
    let parts: Vec<&str> = from.split(['/', '\\']).filter(|p| !p.is_empty()).collect();
    let n = parts.len();
    if n >= 3 {
        let (a, b, file) = (parts[n - 3], parts[n - 2], parts[n - 1]);
        if a.eq_ignore_ascii_case("conf") {
            return format!("conf/{b}/{file}");
        }
        if a.eq_ignore_ascii_case("library") {
            return format!("library/{}/{file}", b.to_lowercase());
        }
    }
    parts[n.saturating_sub(2)..].join("/")
}

/// The pack without full paths of the host's computer in it; itself when
/// there are none.
fn clean_pack(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let mut p = pack::read_bytes(bytes)?;
    let from = [&p.from[0], &p.from[2]].map(|f| below_game_folder(f));
    if from == [&p.from[0][..], &p.from[2][..]] {
        return Ok(bytes.to_vec());
    }
    [p.from[0], p.from[2]] = from;
    Ok(pack::encode(&p))
}

/// The arena packs inside a zone crate, each changed by `f`; the same bytes
/// when nothing changed.
pub fn change_packs(
    bytes: &[u8],
    mut f: impl FnMut(&[u8]) -> Result<Vec<u8>, String>,
) -> Result<Vec<u8>, String> {
    let mut members = zip::read(bytes)?;
    let mut changed = false;
    for (name, data) in &mut members {
        if name.to_lowercase().starts_with("arenas/") {
            let new = f(data)?;
            changed |= new != *data;
            *data = new;
        }
    }
    Ok(if changed {
        zip::write(&members)
    } else {
        bytes.to_vec()
    })
}

/// The files of one zone, as they are found on the host's computer.
struct Collect<'a> {
    base: &'a Path,
    files: Vec<(String, Vec<u8>)>,
    notes: Vec<String>,
}

/// The file in `dir` (below `base`) whose name without `.end` is `stem`, in
/// any letter case.
fn find(base: &Path, dir: &str, stem: &str, end: &str) -> Option<String> {
    let mut all: Vec<String> = std::fs::read_dir(base.join(dir))
        .ok()?
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| {
            n.rsplit_once('.').is_some_and(|(s, e)| {
                s.to_lowercase() == stem.to_lowercase() && e.eq_ignore_ascii_case(end)
            })
        })
        .collect();
    all.sort();
    Some(format!("{dir}/{}", all.into_iter().next_back()?))
}

impl Collect<'_> {
    fn has(&self, path: &str) -> bool {
        let low = path.to_lowercase();
        self.files.iter().any(|(p, _)| p.to_lowercase() == low)
    }

    /// The host's own file there.
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        let at = self.base.join(path);
        let small = std::fs::metadata(&at).is_ok_and(|m| m.len() <= MOST_FILE as u64);
        small.then(|| std::fs::read(at).ok())?
    }

    /// His original at `path`, else the copy the arena has. A file nobody
    /// can use is left out: the arena plays with its own copy.
    fn add(&mut self, path: &str, copy: Option<&[u8]>) {
        if self.has(path) {
            return;
        }
        if let Err(e) = check_path(path) {
            self.notes.push(format!("not sent: {e}"));
            return;
        }
        let mut why = "it isn't there".to_owned();
        let original = self.read(path);
        for bytes in original.into_iter().chain(copy.map(<[u8]>::to_vec)) {
            match check_contents(path, &bytes) {
                Ok(()) => {
                    self.files.push((path.to_owned(), bytes));
                    return;
                }
                Err(e) => why = e,
            }
        }
        self.notes.push(format!("not sent: {path}: {why}"));
    }

    /// Picture pack `name`: the host's folder or .lvz, else the copy.
    fn add_pictures(&mut self, name: &str, copy: Option<&crate::library::PackFiles>) {
        let dirs = std::fs::read_dir(self.base.join("library/packs"));
        let dir = dirs.into_iter().flatten().flatten().find_map(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            (e.path().is_dir() && n.to_lowercase() == name.to_lowercase()).then_some(n)
        });
        if let Some(dir) = dir {
            let list = self.read(&format!("library/packs/{dir}/pack.txt"));
            let list = list.map(|b| String::from_utf8_lossy(&b).into_owned());
            if let Some(Ok(p)) = list.map(|t| modes::pack::parse_pack(&t)) {
                self.add(&format!("library/packs/{dir}/pack.txt"), None);
                for picture in p.pictures() {
                    self.add(&format!("library/packs/{dir}/{picture}"), None);
                }
                return;
            }
        }
        if let Some(path) = find(self.base, "library/packs", name, "lvz") {
            self.add(&path, None);
            return;
        }
        // Everybody has the built-in ones.
        if Library::builtin().packs.contains_key(name) {
            return;
        }
        if let Some(p) = copy {
            let txt = modes::pack::write_pack(&p.pack);
            self.add(
                &format!("library/packs/{name}/pack.txt"),
                Some(txt.as_bytes()),
            );
            for (f, b) in &p.files {
                self.add(&format!("library/packs/{name}/{f}"), Some(b));
            }
        }
    }

    /// An arena of a zone of several: the pack and what it was built from.
    fn add_arena(&mut self, bytes: &[u8]) -> Result<(), String> {
        let p = pack::read_bytes(bytes)?;
        self.add_pack_file(&p, bytes);
        let [settings, map, mode] = &p.from;
        if settings.starts_with("conf/") {
            self.add(settings, Some(p.settings.as_bytes()));
        }
        if let Some((folder, _)) = map.split_once('/') {
            if !folder.eq_ignore_ascii_case(BUILT_IN) {
                self.add(&format!("maps/{map}"), Some(&p.map));
            }
        }
        if mode.starts_with("library/modes/") {
            self.add(mode, Some(p.mode.as_bytes()));
        }
        let start = crate::arena_builder::start_from_bytes(bytes, None)?;
        if let Some((name, files)) = &start.graphics {
            self.add_pictures(name, Some(files));
        }
        let mut pictures: BTreeSet<String> = p.extended.keys().cloned().collect();
        pictures.extend(p.graphics_in_force().into_iter().map(|g| g.1));
        for name in pictures {
            let copy = p.extended.get(&name).map(|b| &b[..]);
            self.add(&format!("extended graphics/{name}"), copy);
        }
        Ok(())
    }

    /// The pack's own file in `arenas\`, found by its name.
    fn add_pack_file(&mut self, p: &ArenaPack, copy: &[u8]) {
        if p.name.is_empty() {
            return;
        }
        for folder in pack::folders(self.base) {
            for e in folder.packs {
                if !e.name.eq_ignore_ascii_case(&p.name) {
                    continue;
                }
                let Some(file) = e.path.file_name().map(|n| n.to_string_lossy()) else {
                    continue;
                };
                let path = format!("arenas/{}/{file}", folder.name);
                let his = self.read(&path).and_then(|b| clean_pack(&b).ok());
                if let (Some(b), Ok(())) = (his, check_path(&path)) {
                    if check_contents(&path, &b).is_ok() {
                        if !self.has(&path) {
                            self.files.push((path, b));
                        }
                        return;
                    }
                }
            }
        }
        let name = &p.name;
        self.add(&format!("arenas/{name}/{name}.arena"), Some(copy));
    }

    /// The pieces an older one-arena crate names, as far as they are the
    /// host's own.
    fn add_pieces(&mut self, c: &zonecrate::ZoneCrate) {
        for (dir, name, end) in [
            ("library/maps", &c.map, "lvl"),
            ("library/ships", &c.ships, "conf"),
            ("library/modes", &c.mode, "mode"),
        ] {
            if let Some(path) = find(self.base, dir, name, end) {
                self.add(&path, None);
            }
        }
        let mode = self.files.iter().find(|f| f.0.ends_with(".mode"));
        let mode = match mode {
            Some((_, text)) => Some(String::from_utf8_lossy(text).into_owned()),
            None => Library::builtin().modes.get(&c.mode).cloned(),
        };
        let graphics = mode
            .and_then(|t| modes::parse(&t).ok())
            .and_then(|m| m.graphics);
        if let Some(g) = graphics {
            self.add_pictures(&g, None);
        }
    }
}

/// Own crate `key` and its arenas get their hidden numbers, if they have
/// none yet.
pub fn number(base: &Path, key: &str) -> Result<(), String> {
    let path = find(base, "crates", key, "crate").ok_or("its crate file isn't there any more")?;
    crate::arena_builder::manage::give_numbers(base, &base.join(path))
}

/// All files of own crate `key` (its file name, any case), the crate first;
/// and notes for the session log.
pub fn collect(base: &Path, key: &str) -> Result<(Vec<SharedFile>, Vec<String>), String> {
    let path = find(base, "crates", key, "crate").ok_or("its crate file isn't there any more")?;
    let mut all = Collect {
        base,
        files: Vec::new(),
        notes: Vec::new(),
    };
    let bytes = all.read(&path).ok_or("its crate file can't be read")?;
    if zonecrate::is_zip(&bytes) {
        let bytes = change_packs(&bytes, clean_pack)?;
        let zone = zonecrate::read_zone(&bytes)?;
        all.files.push((path, bytes));
        for a in &zone.arenas {
            if let zonecrate::ArenaSource::Pack(b) = &a.source {
                all.add_arena(b)
                    .map_err(|e| format!("arena \"{}\": {e}", a.name))?;
            }
        }
    } else {
        let c = zonecrate::parse(&String::from_utf8_lossy(&bytes))?;
        all.files.push((path, bytes));
        all.add_pieces(&c);
    }
    check_list(all.files.iter().map(|(p, b)| (&p[..], b.len())))?;
    let files = all.files.into_iter();
    Ok((
        files.map(|(p, b)| SharedFile::new(p, b)).collect(),
        all.notes,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lan::testzone::{build, conf, folder, put, shared, tree};

    fn paths(files: &[SharedFile]) -> Vec<&str> {
        files.iter().map(|f| &f.path[..]).collect()
    }

    #[test]
    fn the_hosts_own_files_are_found_the_crate_first() {
        let d = folder("collect");
        build(&d);
        let files = shared(&d);
        assert_eq!(files[0].path, "crates/Warzone Night.crate");
        let mut found = paths(&files);
        found.sort();
        let all = tree(&d);
        assert_eq!(found, all.keys().map(String::as_str).collect::<Vec<_>>());
        for f in &files {
            // Nobody learns where the host keeps his game.
            let text = String::from_utf8_lossy(&f.data);
            assert!(!text.contains("Dave Smith"), "{}", f.path);
            if !f.path.ends_with(".arena") && !f.path.ends_with(".crate") {
                assert_eq!(*f.data, all[&f.path], "{} as it is", f.path);
            }
        }
        let p = files.iter().find(|f| f.path.ends_with("My Duel.arena"));
        let p = pack::read_bytes(&p.unwrap().data).unwrap();
        assert_eq!(p.from[0], "conf/pub/pub.conf");
        assert_eq!(p.from[2], "library/modes/My Duel.mode");
        // His own files are as they were.
        assert_eq!(tree(&d), all);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn a_missing_original_is_replaced_by_the_arenas_copy() {
        let d = folder("copies");
        build(&d);
        let all = paths(&shared(&d)).len();
        for gone in ["conf", "maps", "arenas", "library", "extended graphics"] {
            std::fs::remove_dir_all(d.join(gone)).unwrap();
        }
        let files = shared(&d);
        assert_eq!(files.len(), all);
        let conf_file = files.iter().find(|f| f.path == "conf/pub/pub.conf");
        assert_eq!(*conf_file.unwrap().data, conf("Dave's").into_bytes());
        // A broken one too.
        put(&d, "maps/bd/bdeg.lvl", b"");
        put(&d, "library/modes/My Duel.mode", b"kind = nonsense");
        assert_eq!(shared(&d).len(), all);
        std::fs::remove_dir_all(d.join("crates")).unwrap();
        assert!(collect(&d, "warzone night").is_err());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn an_older_one_arena_crate_brings_its_pieces() {
        let d = folder("pieces");
        let text = "name = Mine\nmap = My Map\nships = svs\nmode = turf\nbots =\n";
        let text = text.replace("My Map", "my map");
        put(&d, "crates/Mine.crate", text.as_bytes());
        let map = include_bytes!("../../../../assets/maps/trench.lvl");
        put(&d, "library/maps/My Map.lvl", map);
        put(&d, "library/maps/other.lvl", map);
        let mode = include_str!("../../../../assets/modes/trench-turf.mode");
        put(&d, "library/modes/turf.mode", mode.as_bytes());
        let (files, notes) = collect(&d, "mine").unwrap();
        assert_eq!(notes, [""; 0]);
        assert_eq!(
            paths(&files),
            [
                "crates/Mine.crate",
                "library/maps/My Map.lvl",
                "library/modes/turf.mode"
            ]
        );
        let zone = crate::lan::zone::Zone::own(files).unwrap();
        let g = zone
            .member(0, sim::settings::ShipKind::Warbird, 1, "Ann")
            .unwrap();
        assert_eq!(g.player().frequency, 1);
        assert!(!g.world.flag_game.flags.is_empty() || g.mode_info.needs_flags());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn only_a_zones_places_are_taken() {
        for good in [
            "crates/Warzone Night.crate",
            "conf/pub (Dave)/pub.conf",
            "library/packs/night/pack.txt",
            "library/packs/night/0w.png",
            "library/packs/night.lvz",
            "maps/björn's/x.y.LVL",
        ] {
            assert_eq!(check_path(good), Ok(()));
        }
        for bad in [
            "",
            "x.crate",
            "/crates/x.crate",
            "crates/../x.crate",
            "crates/../../x.crate",
            "conf/../x.conf",
            "conf/./x.conf",
            "conf//x.conf",
            r"conf\x\x.conf",
            r"conf/x/..\..\x.conf",
            "C:/crates/x.crate",
            "crates/C:x.crate",
            "crates/x.crate:stream",
            "crates/x.exe",
            "crates/x.crate.exe",
            "conf/x/x.lvl",
            "conf/x/y/x.conf",
            "conf/x./x.conf",
            "conf/x /x.conf",
            "conf/ x/x.conf",
            "conf/NUL/x.conf",
            "maps/con.x/x.lvl",
            "maps/x/AUX.lvl",
            "maps/x/LPT1 .lvl",
            "maps/x/a\nb.lvl",
            "maps/x/a\u{0}.lvl",
            "library/packs/night/readme.txt",
            "library/x.mode",
            "Crates/x.crate",
            "lan/server.key",
            "subspace-eternal.exe",
            "extended graphics/won.png",
        ] {
            assert!(check_path(bad).is_err(), "{bad:?}");
        }
        assert!(check_path(&format!("maps/x/{}.lvl", "a".repeat(230))).is_err());
        let list = |l: &[(&str, usize)]| check_list(l.iter().copied());
        let c = ("crates/x.crate", 5);
        assert!(list(&[c, ("maps/a/x.lvl", 5)]).is_ok());
        assert!(list(&[("maps/a/x.lvl", 5), c]).is_err(), "the crate first");
        assert!(list(&[c, ("maps/a/x.lvl", 5), ("maps/A/X.lvl", 5)]).is_err());
        assert!(list(&[c, ("maps/a/x.lvl", MOST_FILE + 1)]).is_err());
        let many: Vec<String> = (0..MOST_FILES).map(|i| format!("maps/a/{i}.lvl")).collect();
        let many = |size: usize| many.iter().map(move |p| (&p[..], size));
        assert!(check_list([c].into_iter().chain(many(1))).is_err());
        assert!(check_list([c].into_iter().chain(many(MOST_FILE).take(5))).is_err());
    }

    #[test]
    fn paths_of_any_computer_become_the_games_own() {
        for (full, own) in [
            (r"C:\a b\conf\pub\pub.conf", "conf/pub/pub.conf"),
            ("/home/x/conf/conf/conf/a.conf", "conf/conf/a.conf"),
            (r"D:\g\Library\Modes\x.mode", "library/modes/x.mode"),
            ("conf/pub/pub.conf", "conf/pub/pub.conf"),
            ("SVS (built in)", "SVS (built in)"),
            (r"C:\Users\Dave\secret\x.conf", "secret/x.conf"),
            ("", ""),
        ] {
            assert_eq!(below_game_folder(full), own);
        }
    }

    #[test]
    fn a_crate_that_unpacks_to_too_much_is_refused() {
        let big = vec![0u8; 70 << 20];
        let files: Vec<_> = (0..4).map(|i| (format!("{i}"), big.clone())).collect();
        let zip = zip::build(&files, true);
        assert!(zip.len() < 2 << 20);
        assert!(zip::read(&zip).unwrap_err().contains("too large"));
    }

    /// What is in a crate is checked as well: that is what gets played.
    #[test]
    fn huge_pictures_and_endless_arenas_are_refused() {
        // Only the header counts: 60000 x 60000.
        let mut huge = crate::lan::testzone::PICTURE.to_vec();
        huge[16..24].copy_from_slice(&[0, 0, 0xEA, 0x60, 0, 0, 0xEA, 0x60]);
        let crc = zip::crc32(&huge[12..29]).to_be_bytes();
        huge[29..33].copy_from_slice(&crc);
        assert_eq!(pixels(&huge), Some(3_600_000_000));
        let mut p = pack::read_bytes(&pack::sample_bytes("x")).unwrap();
        p.extended.insert("a/x.png".into(), huge);
        let zone = |b: Vec<u8>, n: usize| {
            let arena = zonecrate::ZoneArena {
                name: "x".into(),
                source: zonecrate::ArenaSource::Pack(b),
                copy_of: None,
            };
            let one = zonecrate::write_zone("Z", &[arena]);
            let mut files = zip::read(&one).unwrap();
            files[0].1.extend("subarena = pack:x\n".repeat(n).bytes());
            zip::write(&files)
        };
        let check = |b: &[u8]| check_contents("crates/z.crate", b);
        let e = check(&zone(pack::encode(&p), 0)).unwrap_err();
        assert!(e.contains("too large"), "{e}");
        assert!(check(&zone(pack::sample_bytes("x"), 1)).is_ok());
        assert!(check(&zone(pack::sample_bytes("x"), 3000)).is_err());
    }

    #[test]
    fn numbers_are_given_once_and_kept() {
        let d = folder("numbers");
        build(&d);
        number(&d, "warzone night").unwrap();
        let once = tree(&d);
        number(&d, "warzone night").unwrap();
        assert_eq!(tree(&d), once, "never again");
        let zone = &once["crates/Warzone Night.crate"];
        let n = zonecrate::number_of(zone).unwrap();
        let c = zonecrate::read_zone(zone).unwrap();
        let mut seen = BTreeSet::from([n.clone()]);
        for (a, name) in c.arenas.iter().zip(["My Duel", "Night Turf"]) {
            let zonecrate::ArenaSource::Pack(b) = &a.source else {
                panic!()
            };
            let inside = pack::read_bytes(b).unwrap().number;
            let own = pack::read_bytes(&once[&format!("arenas/{name}/{name}.arena")]);
            assert_eq!(own.unwrap().number, inside);
            assert!(seen.insert(inside), "all different");
        }
        // Renaming an arena changes no number.
        let at = d.join("arenas/My Duel/My Duel.arena");
        crate::arena_builder::manage::rename(&d, &at, "Other").unwrap();
        let after = tree(&d);
        let zone = &after["crates/Warzone Night.crate"];
        assert_eq!(zonecrate::number_of(zone), Some(n));
        let p = pack::read_bytes(&after["arenas/Other/Other.arena"]).unwrap();
        assert!(seen.contains(&p.number));
        // An older one-arena crate.
        let text = "name = T\nmap = svs\nships = svs\nmode = none\n\n[Lineup]\nnumber = 5\n";
        put(&d, "crates/t.crate", text.as_bytes());
        number(&d, "t").unwrap();
        let t = std::fs::read(d.join("crates/t.crate")).unwrap();
        assert_eq!(zonecrate::number_of(&t).unwrap().len(), 32);
        assert!(String::from_utf8(t)
            .unwrap()
            .ends_with("[Lineup]\nnumber = 5\n"));
        let _ = std::fs::remove_dir_all(d);
    }
}
