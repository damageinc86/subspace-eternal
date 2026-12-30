//! Public beacon files (owner, 2026-12-25): what "Export beacon" writes and
//! Zone Host serves. A zip with everything players download, laid out as in
//! the game's folder, and the bots. It holds no keys, so it is safe to share.

use crate::arena_builder::zip;
use crate::lan::{files, orders::MOST_BOTS, zone::Zone, BUILT_IN};
use crate::rights::Rule;
use bots::set::BotSet;
use server::SharedFile;
use std::path::Path;

/// The file's ending, and the folder beside the game they go to.
pub const ENDING: &str = "beacon";
pub const FOLDER: &str = "public beacons";
const TOO_MANY: &str = "This beacon has too many bots in one arena or bot set.";
const FORMAT: u32 = 1;
const ABOUT: &str = "beacon.txt";
pub const MOST_SETS: usize = 100;
/// Longest text file in it (a bot set, an arena's bots).
const MOST_TEXT: usize = 256 << 10;

/// An arena's bots in a public zone.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ArenaBots {
    pub arena: String,
    /// The line-up it starts with, as in a zone's bot file
    /// (`bot_files::zone_text`). None: as the crate has it.
    pub start: Option<String>,
    pub rule: Rule,
}

#[derive(Clone, Debug)]
pub struct BeaconFile {
    pub name: String,
    /// The zone's hidden number: a newer beacon of the same zone goes on
    /// with its records.
    pub number: String,
    /// The game's version that wrote it.
    pub made_with: String,
    /// A built-in zone's key, which needs no files.
    pub built_in: Option<String>,
    /// The crate first.
    pub files: Vec<SharedFile>,
    /// Bot sets of the maker's own.
    pub sets: Vec<BotSet>,
    pub arenas: Vec<ArenaBots>,
}

impl BeaconFile {
    /// The zone in it, ready to run.
    pub fn zone(&self) -> Result<Zone, String> {
        match &self.built_in {
            Some(k) => Zone::built_in(k),
            None => Zone::own(self.files.clone()),
        }
    }

    /// The bot sets to choose from: the game's own, and those in the file
    /// (which replace one of the same name).
    pub fn all_sets(&self) -> Vec<BotSet> {
        let mut all = bots::set::builtin_sets();
        for s in &self.sets {
            match (all.iter_mut()).find(|a| a.name.eq_ignore_ascii_case(&s.name)) {
                Some(a) => *a = s.clone(),
                None => all.push(s.clone()),
            }
        }
        all
    }
}

/// One line of text, for a `key = value` line.
fn one_line(s: &str) -> String {
    let clean: String = s.chars().filter(|c| !c.is_control()).collect();
    clean.trim().to_owned()
}

/// The beacon file of zone `key` (a built-in zone's key, or an own crate's
/// file name) in the game folder `base`, with the bot sets `sets`.
pub fn export(base: &Path, key: &str, sets: &[BotSet]) -> Result<Vec<u8>, String> {
    let built_in = BUILT_IN.iter().any(|(k, _)| *k == key);
    let zone = if built_in {
        Zone::built_in(key)?
    } else {
        files::number(base, key)?;
        let (files, notes) = files::collect(base, key)?;
        for n in notes {
            crate::freeze_log::event(format_args!("beacon: {n}"));
        }
        Zone::own(files)?
    };
    // It must run, or whoever gets the file finds out. Its bots are written
    // out: a set the crate names may be on this computer only.
    let mut arenas = Vec::new();
    for (i, arena) in zone.arenas().into_iter().enumerate() {
        let g = (zone.host(i)).map_err(|e| format!("arena \"{arena}\": {e}"))?;
        let l = &g.bots.lineup;
        let who = bots::admin::Permissions::launcher("You");
        arenas.push(ArenaBots {
            start: (!l.bots.is_empty()).then(|| crate::bot_files::zone_text(l, &who)),
            arena,
            rule: Rule::default(),
        });
    }
    let bytes = write(&BeaconFile {
        name: zone.name().to_owned(),
        number: zone.number(),
        made_with: env!("CARGO_PKG_VERSION").into(),
        built_in: built_in.then(|| key.to_owned()),
        files: zone.files.clone(),
        sets: sets.to_vec(),
        arenas,
    });
    // And be readable.
    read(&bytes)?;
    Ok(bytes)
}

pub fn write(b: &BeaconFile) -> Vec<u8> {
    let mut about = format!(
        "; A zone for Zone Host (Subspace Eternal)\nformat = {FORMAT}\nname = {}\nnumber = {}\nmade with = {}\n",
        one_line(&b.name),
        one_line(&b.number),
        one_line(&b.made_with)
    );
    if let Some(k) = &b.built_in {
        about += &format!("built in = {k}\n");
    }
    let mut parts = Vec::new();
    for (i, a) in b.arenas.iter().enumerate() {
        about += &format!("\narena = {}\n{}", one_line(&a.arena), a.rule.text());
        if let Some(t) = &a.start {
            parts.push((format!("arena bots/{i}.txt"), t.clone().into_bytes()));
        }
    }
    for (i, s) in b.sets.iter().enumerate() {
        let text = bots::set::write_set(s).into_bytes();
        parts.push((format!("bots/{i}.txt"), text));
    }
    let files = (b.files.iter()).map(|f| (format!("files/{}", f.path), f.data.to_vec()));
    let mut all = vec![(ABOUT.to_owned(), about.into_bytes())];
    all.extend(parts);
    all.extend(files);
    zip::write(&all)
}

pub fn read(bytes: &[u8]) -> Result<BeaconFile, String> {
    let entries = zip::read(bytes)
        .map_err(|e| format!("This isn't a whole beacon file. Copy it again. ({e})"))?;
    let (_, about) = (entries.iter())
        .find(|(n, _)| n == ABOUT)
        .ok_or("This isn't a beacon file. Export one in the game: Deployment, Export beacon.")?;
    let about = String::from_utf8_lossy(about).into_owned();
    let mut b = BeaconFile {
        name: String::new(),
        number: String::new(),
        made_with: String::new(),
        built_in: None,
        files: Vec::new(),
        sets: Vec::new(),
        arenas: Vec::new(),
    };
    let mut format = 0;
    for line in about.lines().map(str::trim).filter(|l| !l.starts_with(';')) {
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let (k, v) = (k.trim(), one_line(v));
        match (k, b.arenas.last_mut()) {
            ("arena", _) => b.arenas.push(ArenaBots {
                arena: v,
                ..Default::default()
            }),
            (_, Some(a)) => {
                // (Pilots belong to a zone's own database: whoever made the
                // file could name anybody.)
                if k != "pilot" {
                    a.rule.line(k, &v);
                }
            }
            ("format", _) => format = v.parse().unwrap_or(0),
            ("name", _) => b.name = v,
            ("number", _) => b.number = v,
            ("made with", _) => b.made_with = v,
            ("built in", _) => b.built_in = Some(v),
            _ => {}
        }
    }
    if format > FORMAT {
        return Err("This beacon was made with a newer version of the game.".into());
    }
    if format == 0 || b.name.is_empty() || b.number.is_empty() {
        return Err("This beacon file is damaged. Export it again in the game.".into());
    }
    let text = |data: Vec<u8>| -> Result<String, String> {
        if data.len() > MOST_TEXT {
            return Err("A bot file in this beacon is too long.".into());
        }
        Ok(String::from_utf8_lossy(&data).into_owned())
    };
    let mut raw = Vec::new();
    for (name, data) in entries {
        if let Some(path) = name.strip_prefix("files/") {
            raw.push((path.to_owned(), data));
        } else if name.starts_with("bots/") {
            let (set, _) = bots::set::parse_set(&text(data)?);
            if set.bots.len() > MOST_BOTS {
                return Err(TOO_MANY.into());
            }
            let known = |s: &BotSet| s.name.eq_ignore_ascii_case(&set.name);
            if b.sets.len() < MOST_SETS && !set.name.is_empty() && !b.sets.iter().any(known) {
                b.sets.push(set);
            }
        } else if let Some(i) = name.strip_prefix("arena bots/") {
            let i: Option<usize> = i.strip_suffix(".txt").and_then(|i| i.parse().ok());
            let text = text(data)?;
            if bots::set::parse_set(&text).0.bots.len() > MOST_BOTS {
                return Err(TOO_MANY.into());
            }
            if let Some(a) = i.and_then(|i| b.arenas.get_mut(i)) {
                a.start = Some(text);
            }
        }
    }
    if b.built_in.is_some() {
        raw.clear();
    } else {
        // (Checks that the crate comes first, too.)
        files::check_list(raw.iter().map(|(p, d)| (&p[..], d.len())))?;
    }
    b.files = (raw.into_iter())
        .map(|(p, d)| SharedFile::new(p, d))
        .collect();
    // The files' contents are checked while the zone is made of them.
    let zone = b.zone()?;
    // One entry for each arena, in the zone's order.
    let told = std::mem::take(&mut b.arenas);
    b.arenas = (zone.arenas().into_iter())
        .map(|arena| {
            (told.iter())
                .find(|a| a.arena == arena)
                .cloned()
                .unwrap_or(ArenaBots {
                    arena,
                    ..Default::default()
                })
        })
        .collect();
    Ok(b)
}

/// The file name for a zone's beacon: its name, without what Windows
/// doesn't take.
pub fn file_name(zone: &str) -> String {
    let clean: String = zone
        .chars()
        .map(|c| {
            if c.is_control() || r#"<>:"/\|?*"#.contains(c) {
                ' '
            } else {
                c
            }
        })
        .collect();
    let clean = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    let clean = clean.trim_end_matches('.').trim();
    let stem: String = clean.chars().take(60).collect();
    let device = crate::mode_editor::files::windows_device(stem.split('.').next().unwrap_or(""));
    if stem.trim().is_empty() || device {
        return format!("zone {stem}.{ENDING}").replace(" .", ".");
    }
    format!("{}.{ENDING}", stem.trim())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lan::testzone::{build, folder, shared};
    use crate::rights::Who;

    fn exported(name: &str) -> (std::path::PathBuf, Vec<u8>) {
        let base = folder(name);
        build(&base);
        let mut own = bots::set::builtin_sets()[0].clone();
        own.name = "My own pilots".into();
        let bytes = export(&base, "warzone night", &[own]).unwrap();
        (base, bytes)
    }

    fn list(files: &[SharedFile]) -> Vec<(&str, [u8; 32])> {
        files.iter().map(|f| (&f.path[..], f.sha)).collect()
    }

    #[test]
    fn it_holds_what_a_lan_download_does_and_the_bots() {
        let (base, bytes) = exported("beacon-same");
        let b = read(&bytes).unwrap();
        assert_eq!(list(&b.files), list(&shared(&base)));
        assert_eq!(b.name, "Warzone Night");
        assert_eq!(b.number.len(), 32, "a number of its own");
        assert_eq!(b.arenas.len(), 3);
        assert_eq!(b.sets.len(), 1);
        assert!(b.all_sets().iter().any(|s| s.name == "My own pilots"));
        assert_eq!(b.zone().unwrap().number(), b.number);
        // Exported again it is the same zone still.
        let again = read(&export(&base, "warzone night", &[]).unwrap()).unwrap();
        assert_eq!(again.number, b.number);
    }

    #[test]
    fn rules_and_line_ups_survive() {
        let (_, bytes) = exported("beacon-rules");
        let mut b = read(&bytes).unwrap();
        b.arenas[1].rule = Rule {
            who: Who::Everyone,
            sets: vec!["My own pilots".into()],
            pilots: Vec::new(),
            most: 12,
        };
        b.arenas[2].start = Some("Deploy=on\nBot=Ace, Spider, 0, Normal, Pub\n".into());
        let c = read(&write(&b)).unwrap();
        assert_eq!(c.arenas, b.arenas);
        assert_eq!(list(&c.files), list(&b.files));
        let mut named = b.clone();
        named.arenas[1].rule.choose("Dave", Some([5; 32]));
        assert_eq!(read(&write(&named)).unwrap().arenas, b.arenas);
    }

    /// So many of one name would keep whoever opens it busy for minutes.
    #[test]
    fn a_crowd_of_bots_is_refused() {
        let (_, bytes) = exported("beacon-crowd");
        let good = read(&bytes).unwrap();
        for (n, fine) in [(MOST_BOTS, true), (13_000, false)] {
            let text = "Bot=Ace, Spider, 0, Easy, Pub\n".repeat(n);
            let mut b = good.clone();
            b.arenas[0].start = Some(text.clone());
            assert_eq!(read(&write(&b)).is_ok(), fine, "{n}");
            let mut b = good.clone();
            b.sets[0] = bots::set::parse_set(&format!("Name=Many\n{text}")).0;
            if b.sets[0].name.is_empty() {
                b.sets[0].name = "Many".into();
            }
            assert_eq!(read(&write(&b)).is_ok(), fine, "{n} in a set");
        }
    }

    #[test]
    fn nothing_of_this_computer_is_told() {
        let (base, bytes) = exported("beacon-private");
        let here = base.to_string_lossy().into_owned();
        for (name, data) in zip::read(&bytes).unwrap() {
            let all = String::from_utf8_lossy(&data);
            assert!(
                !all.contains(&here) && !all.contains("Dave Smith"),
                "{name}"
            );
        }
    }

    #[test]
    fn built_in_zones_need_no_files() {
        for (key, name) in BUILT_IN {
            let b = read(&export(&folder("beacon-builtin"), key, &[]).unwrap()).unwrap();
            assert_eq!((&b.name[..], b.files.len()), (name, 0));
            assert_eq!(b.number, key);
            assert!(b.zone().is_ok());
        }
        assert!(export(&folder("beacon-none"), "nothing", &[]).is_err());
    }

    /// Zone Host has neither the maker's `bots` folder nor his crates.
    #[test]
    fn bots_of_the_makers_own_fly_elsewhere_too() {
        let base = folder("beacon-own-bots");
        let text = crate::library::Library::builtin().crates["svs"].clone();
        let mut c = crate::zonecrate::parse(&text).unwrap();
        c.name = "Mine".into();
        c.bots.clear();
        c.lineup = Some("Deploy=on\nBot=Ace, Spider, 0, Normal, Pub\nSpawn0=300,301,7\n".into());
        let crate_text = crate::zonecrate::write(&c);
        crate::lan::testzone::put(&base, "crates/mine.crate", crate_text.as_bytes());
        let mut b = read(&export(&base, "mine", &[]).unwrap()).unwrap();
        let start = b.arenas[0].start.clone().unwrap();
        assert!(start.contains("Bot=Ace, Spider"), "{start}");
        // As if the crate had named a set nobody else has.
        let named = crate_text.replace("bots =", "bots = Secret set\nx =");
        let named = named.split("[Lineup]").next().unwrap().as_bytes().to_vec();
        b.files[0] = SharedFile::new(b.files[0].path.clone(), named);
        let zone = b.zone().unwrap();
        assert!(zone.host(0).is_err(), "it isn't here");
        let g = zone.host_with(0, Some(&start)).unwrap();
        assert_eq!(g.bots.lineup.bots[0].spec.name, "Ace");
        assert!(g.bots.lineup.deploy_all);
    }

    #[test]
    fn cut_off_or_foreign_files_are_refused() {
        let (base, bytes) = exported("beacon-cut");
        for n in 0..97 {
            assert!(read(&bytes[..bytes.len() * n / 97]).is_err(), "{n}/97");
        }
        assert!(read(crate::lan::testzone::PICTURE).is_err());
        let pack = std::fs::read(base.join("arenas/My Duel/My Duel.arena")).unwrap();
        let e = read(&pack).unwrap_err();
        assert!(e.contains("isn't a beacon file"), "{e}");
        let zone = std::fs::read(base.join("crates/Warzone Night.crate")).unwrap();
        assert!(read(&zone).is_err());
    }

    #[test]
    fn hostile_files_are_refused() {
        let (_, bytes) = exported("beacon-hostile");
        let good = zip::read(&bytes).unwrap();
        let with = |name: &str, data: &[u8]| {
            let mut f = good.clone();
            f.push((name.to_owned(), data.to_vec()));
            read(&zip::write(&f))
        };
        assert!(with("files/../../evil.conf", b"").is_err());
        assert!(with("files/conf/a/evil.exe", b"").is_err());
        assert!(with("files/conf/pub/PUB.conf", b"").is_err(), "twice");
        assert!(with("bots/9.txt", &vec![b'x'; MOST_TEXT + 1]).is_err());
        // Bots of an arena that isn't there, or a set without a name: left out.
        assert_eq!(with("arena bots/77.txt", b"x").unwrap().arenas.len(), 3);
        assert_eq!(with("bots/9.txt", b"Bot=x").unwrap().sets.len(), 1);
    }

    #[test]
    fn a_newer_format_says_so() {
        let (_, bytes) = exported("beacon-newer");
        let mut f = zip::read(&bytes).unwrap();
        let text = String::from_utf8(f[0].1.clone()).unwrap();
        f[0].1 = text.replace("format = 1", "format = 2").into_bytes();
        assert_eq!(
            read(&zip::write(&f)).unwrap_err(),
            "This beacon was made with a newer version of the game."
        );
    }

    #[test]
    fn file_names_suit_windows() {
        assert_eq!(file_name("Warzone Night"), "Warzone Night.beacon");
        assert_eq!(file_name(" A/B: \"C\"? "), "A B C.beacon");
        assert_eq!(file_name("CON"), "zone CON.beacon");
        assert_eq!(file_name("???"), "zone.beacon");
        assert_eq!(file_name("End."), "End.beacon");
    }
}
