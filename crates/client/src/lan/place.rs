//! Puts a downloaded zone's files in the player's folders (owner,
//! 2026-12-23): the same folders and files the host has, never touching a
//! file of the player's own. Where he has a different one the host's goes
//! beside it, with the host's name: `conf\pub (Dave)\pub.conf`; and what
//! named it names that one.
//!
//! What each download wrote is kept in `lan-downloads\`, so that next time
//! an untouched file can be brought up to date and a changed one is known
//! to be the player's.

use super::files::{self, change_packs};
use crate::arena_builder::pack;
use crate::{library, zonecrate};
use net::cert::sha256;
use server::SharedFile;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

const RECORDS: &str = "lan-downloads";
const INCOMING: &str = "incoming-";
/// One download at a time goes into the folders.
static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// What is known of a file that came from a host.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Record {
    /// The host's file.
    host: [u8; 32],
    /// Where it went.
    placed: String,
    /// What was written there; `None`: the player had the same one already,
    /// and it is his.
    written: Option<[u8; 32]>,
}

/// By the host's path in small letters.
type Records = BTreeMap<String, Record>;

fn hex(sha: &[u8; 32]) -> String {
    sha.iter().map(|b| format!("{b:02x}")).collect()
}

fn from_hex(t: &str) -> Option<[u8; 32]> {
    let mut out = [0; 32];
    if t.len() != 64 || !t.is_ascii() {
        return None;
    }
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(&t[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(out)
}

fn write_records(zone: &str, host: &str, all: &Records) -> String {
    let mut t = format!(
        "; Files of the zone \"{zone}\" from {host} (LAN). The game reads this to\n; know which \
         files are still as they came: please leave it alone.\n"
    );
    for (path, r) in all {
        let written = r.written.map_or("-".into(), |w| hex(&w));
        t += &format!("{path}\t{}\t{}\t{written}\n", hex(&r.host), r.placed);
    }
    t
}

fn read_records(text: &str) -> Records {
    (text.lines())
        .filter(|l| !l.starts_with(';'))
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            let [path, host, placed, written] = f[..] else {
                return None;
            };
            files::check_placed(placed).ok()?;
            Some((
                path.to_owned(),
                Record {
                    host: from_hex(host)?,
                    placed: placed.to_owned(),
                    written: from_hex(written),
                },
            ))
        })
        .collect()
}

/// `text` as part of a file name.
fn for_file_name(text: &str, else_: &str) -> String {
    let ok = |c: char| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_');
    let kept: String = text.chars().filter(|c| ok(*c)).collect();
    let kept = kept.split_whitespace().collect::<Vec<_>>().join(" ");
    if kept.is_empty() {
        else_.to_owned()
    } else {
        kept
    }
}

/// Whom a zone came from.
#[derive(Clone, Debug)]
pub struct From {
    pub host: String,
    /// His server's own number, the same every time.
    pub id: String,
    pub zone: String,
}

impl From {
    fn record_path(&self) -> String {
        let id = for_file_name(&self.id, "0");
        format!("{RECORDS}/{id}-{}.txt", for_file_name(&self.zone, "zone"))
    }

    /// What this host's zones wrote here: this zone's, and all files that
    /// are still his: where, and what was written.
    fn records(&self, base: &Path) -> (Records, BTreeSet<(String, [u8; 32])>) {
        let own = self.record_path();
        let start = format!("{}-", for_file_name(&self.id, "0"));
        let mut mine = Records::new();
        let mut his = BTreeSet::new();
        for e in std::fs::read_dir(base.join(RECORDS))
            .into_iter()
            .flatten()
            .flatten()
        {
            let name = e.file_name().to_string_lossy().into_owned();
            if !name.starts_with(&start) {
                continue;
            }
            let r = read_records(&std::fs::read_to_string(e.path()).unwrap_or_default());
            his.extend(
                r.values()
                    .filter_map(|r| Some((r.placed.to_lowercase(), r.written?))),
            );
            if format!("{RECORDS}/{name}").eq_ignore_ascii_case(&own) {
                mine = r;
            }
        }
        (mine, his)
    }
}

/// The files of which this computer has the very same, so they needn't be
/// sent: their contents. `files`: path and SHA-256.
pub fn have(base: &Path, from: &From, files: &[(String, [u8; 32])]) -> Vec<Option<Vec<u8>>> {
    let (records, _) = from.records(base);
    let read = |path: &str, sha: &[u8; 32]| {
        let at = base.join(path);
        let small = std::fs::metadata(&at).is_ok_and(|m| m.len() <= files::MOST_FILE as u64);
        let b = small.then(|| std::fs::read(at).ok())??;
        (sha256(&b) == *sha).then_some(b)
    };
    (files.iter())
        .map(|(path, sha)| {
            read(path, sha).or_else(|| read(&records.get(&path.to_lowercase())?.placed, sha))
        })
        .collect()
}

/// What gets another name when the player has one already: a folder, or a
/// lone file. Its place, its name, and for a file its ending.
fn unit(path: &str) -> (String, String, String) {
    let parts: Vec<&str> = path.split('/').collect();
    let (dir, name) = match parts[..] {
        [a, b, _, _] => (format!("{a}/{b}"), parts[2]),
        [a @ ("conf" | "maps" | "arenas" | "extended graphics"), _, _] => (a.to_owned(), parts[1]),
        _ => (parts[..parts.len() - 1].join("/"), parts[parts.len() - 1]),
    };
    let folder = parts.len() > dir.split('/').count() + 1;
    match name.rsplit_once('.') {
        Some((stem, end)) if !folder => (dir, stem.to_owned(), format!(".{end}")),
        _ => (dir, name.to_owned(), String::new()),
    }
}

/// The names the host's things got here, where they aren't his: `conf/pub`
/// (small letters) -> what was added (` (Dave)`).
#[derive(Default)]
struct Moved(BTreeMap<String, String>);

impl Moved {
    fn added(&self, dir: &str, name: &str) -> Option<&str> {
        let key = format!("{dir}/{name}").to_lowercase();
        self.0.get(&key).map(String::as_str)
    }

    fn name(&self, dir: &str, name: &str) -> Option<String> {
        Some(format!("{name}{}", self.added(dir, name)?))
    }

    /// `folder/file` with the folder's new name.
    fn in_folder(&self, dir: &str, path: &str) -> Option<String> {
        let (folder, file) = path.split_once('/')?;
        Some(format!("{}/{file}", self.name(dir, folder)?))
    }

    /// A game mode's text, naming things as they are called here. `added`:
    /// what the mode's own name got.
    fn mode(&self, text: &str, added: Option<&str>) -> String {
        let mut out = String::new();
        let mut details = false;
        for piece in text.split_inclusive('\n') {
            let line = piece.trim_end_matches(['\r', '\n']);
            details |= line.trim().eq_ignore_ascii_case("[details]");
            let new = match line.split_once('=') {
                Some((k, v)) if !details && !line.trim_start().starts_with(';') => {
                    self.mode_line(k.trim(), v.trim())
                }
                _ => None,
            };
            match new {
                Some(l) => {
                    out += &l;
                    out += &piece[line.len()..];
                }
                None => out += piece,
            }
        }
        match (added, modes::parse(text)) {
            (Some(a), Ok(m)) => modes::set_name(&out, &format!("{}{a}", m.name)),
            _ => out,
        }
    }

    fn mode_line(&self, key: &str, value: &str) -> Option<String> {
        let low = key.to_lowercase();
        let new = match low.as_str() {
            "map folder" => self.name("maps", value)?,
            "settings folder" => self.name("conf", value)?,
            "graphics" => self.name("library/packs", value)?,
            _ if low.starts_with("graphic ") => {
                let on = key.split_once(" on ");
                let map = on.and_then(|(_, m)| self.in_folder("maps", m.trim()));
                let picture = self.in_folder("extended graphics", value);
                if map.is_none() && picture.is_none() {
                    return None;
                }
                let key = match (on, map) {
                    (Some((slot, _)), Some(m)) => format!("{slot} on {m}"),
                    _ => key.to_owned(),
                };
                return Some(format!(
                    "{key} = {}",
                    picture.unwrap_or_else(|| value.to_owned())
                ));
            }
            _ => return None,
        };
        Some(format!("{key} = {new}"))
    }

    /// An arena pack naming things as they are called here; the same bytes
    /// when nothing it names has another name. `added`: what its own name
    /// got.
    fn pack(&self, bytes: &[u8], added: Option<&str>) -> Result<Vec<u8>, String> {
        let old = pack::read_bytes(bytes)?;
        let mut p = old.clone();
        let stem = |file: &str| {
            file.rsplit_once('.')
                .map_or(file.to_owned(), |f| f.0.into())
        };
        let mode = old.from[2]
            .strip_prefix("library/modes/")
            .and_then(|f| self.added("library/modes", &stem(f)));
        if let Some(a) = mode {
            p.mode_name = format!("{}{a}.mode", stem(&p.mode_name));
            p.from[2] = format!("{}{a}.mode", stem(&old.from[2]));
        }
        p.mode = self.mode(&old.mode, mode);
        if let Some(f) = (old.from[0].strip_prefix("conf/")).and_then(|f| self.in_folder("conf", f))
        {
            p.from[0] = format!("conf/{f}");
        }
        if let Some(f) = self.in_folder("maps", &old.from[1]) {
            p.from[1] = f;
        }
        if let Some((name, _)) = &mut p.graphics {
            if let Some(n) = self.name("library/packs", name) {
                // Library names are in small letters.
                *name = n.to_lowercase();
            }
        }
        let picture = |n: &String| {
            self.in_folder("extended graphics", n)
                .unwrap_or_else(|| n.clone())
        };
        p.extended = (old.extended.iter())
            .map(|(n, b)| (picture(n), b.clone()))
            .collect();
        if let Some(list) = &mut p.assignments {
            for g in list {
                g.1 = picture(&g.1);
            }
        }
        if let Some(a) = added {
            p.name += a;
        }
        if p == old {
            return Ok(bytes.to_vec());
        }
        if old.assignments.is_none() {
            // An older pack's graphics hang on its map's folder: from now
            // on it has a list of its own.
            let list = old.graphics_in_force();
            if !list.is_empty() {
                p.assignments = Some(list.iter().map(|g| (g.0, picture(&g.1))).collect());
            }
        }
        Ok(pack::encode(&p))
    }

    /// A zone crate likewise. `packs`: the arena folder of each pack.
    fn zone(&self, bytes: &[u8], packs: &BTreeMap<String, String>) -> Result<Vec<u8>, String> {
        if !zonecrate::is_zip(bytes) {
            let text = String::from_utf8_lossy(bytes);
            let mut out = String::new();
            let mut lineup = false;
            for piece in text.split_inclusive('\n') {
                lineup |= piece.trim().eq_ignore_ascii_case("[lineup]");
                let new = piece.split_once('=').and_then(|(k, v)| {
                    let dir = match k.trim().to_lowercase().as_str() {
                        "map" => "library/maps",
                        "ships" => "library/ships",
                        "mode" => "library/modes",
                        _ => return None,
                    };
                    let new = self.name(dir, v.trim()).filter(|_| !lineup)?;
                    // Library names are in small letters.
                    let end = &piece[piece.trim_end_matches(['\r', '\n']).len()..];
                    Some(format!("{} = {}{end}", k.trim(), new.to_lowercase()))
                });
                out += new.as_deref().unwrap_or(piece);
            }
            return Ok(if out == *text {
                bytes.to_vec()
            } else {
                out.into_bytes()
            });
        }
        // (The arenas keep their names, for `?go`; the packs in them don't.)
        change_packs(bytes, |b| {
            let name = pack::read_bytes(b)?.name.to_lowercase();
            let folder = packs.get(&name);
            self.pack(b, folder.and_then(|f| self.added("arenas", f)))
        })
    }
}

/// What happened to the files.
#[derive(Debug, Default)]
pub struct Placed {
    /// For the session log, a line for each file.
    pub lines: Vec<String>,
    /// Files written.
    pub written: usize,
    /// What went beside something of the player's: (his, the host's).
    pub beside: Vec<(String, String)>,
}

struct Change {
    path: String,
    before: Option<Vec<u8>>,
    after: Vec<u8>,
}

/// One file's fate in one place.
enum Fate {
    /// The very same is there.
    Same,
    /// The player changed it, the host didn't: his stays.
    His,
    Write(Vec<u8>),
}

struct Placing<'a> {
    base: &'a Path,
    records: Records,
    /// Untouched files from this host.
    from_host: BTreeSet<(String, [u8; 32])>,
    moved: Moved,
    /// Pack names (small letters) -> their folder in `arenas`.
    packs: BTreeMap<String, String>,
    /// Places given to the host's things in this run (small letters).
    given: BTreeSet<String>,
}

impl Placing<'_> {
    /// The file as it is to be here, its unit's name with `added` behind.
    fn wanted(&self, f: &SharedFile, added: &str) -> Result<(String, Vec<u8>), String> {
        let (dir, name, end) = unit(&f.path);
        let own = (!added.is_empty()).then_some(added);
        let mut path = f.path.clone();
        if own.is_some() {
            let rest = &f.path[dir.len() + 1 + name.len() + end.len()..];
            path = format!("{dir}/{name}{added}{end}{rest}");
            if dir == "arenas" {
                // Packs are told apart by name: theirs changes too.
                if let Some((start, end)) = path.rsplit_once('.') {
                    path = format!("{start}{added}.{end}");
                }
            }
        }
        let text = || String::from_utf8_lossy(&f.data).into_owned();
        let bytes = match dir.as_str() {
            "library/modes" => {
                let (old, new) = (text(), self.moved.mode(&text(), own));
                if new == old {
                    f.data.to_vec()
                } else {
                    new.into_bytes()
                }
            }
            "arenas" => self.moved.pack(&f.data, own)?,
            "crates" => self.moved.zone(&f.data, &self.packs)?,
            _ => f.data.to_vec(),
        };
        Ok((path, bytes))
    }

    /// Whether something else here has the name this would get.
    fn name_taken(&self, dir: &str, path: &str, bytes: &[u8]) -> bool {
        let file = path.rsplit('/').next().unwrap_or("");
        let key = file.rsplit_once('.').map_or(file, |f| f.0).to_lowercase();
        // A file of a built-in thing's name takes its place everywhere, in
        // the player's own zones too.
        let own = library::Library::builtin();
        let text = String::from_utf8_lossy(bytes);
        let built_in = match dir {
            "library/maps" => own.maps.get(&key).is_some_and(|m| m != bytes),
            "library/ships" => own.ships.get(&key).is_some_and(|s| *s != text),
            "library/modes" => own.modes.get(&key).is_some_and(|m| *m != text),
            "crates" => own.crates.contains_key(&key),
            _ => false,
        };
        if built_in {
            return true;
        }
        match dir {
            "library/packs" => {
                // A folder and a .lvz of one name are the same pack.
                let parts: Vec<&str> = path.split('/').collect();
                let (name, other) = match parts[..] {
                    [_, _, folder, _] => (folder.to_lowercase(), format!("{folder}.lvz")),
                    _ => (
                        key.clone(),
                        file.rsplit_once('.').map_or("", |f| f.0).into(),
                    ),
                };
                own.packs.contains_key(&name)
                    || self.base.join("library/packs").join(other).exists()
            }
            "arenas" => {
                let at = self.base.join(path);
                let stem = |p: &Path| p.file_stem().map(|s| s.to_string_lossy().to_lowercase());
                let folder = |p: &Path| p.parent().map(|d| d.to_string_lossy().to_lowercase());
                (pack::folders(self.base).iter().flat_map(|f| &f.packs))
                    .any(|e| stem(&e.path) == stem(&at) && folder(&e.path) != folder(&at))
            }
            "library/modes" => {
                let Ok(m) = modes::parse(&text) else {
                    return false;
                };
                (crate::mode_editor::files::list(self.base).iter())
                    .any(|o| o.key != key && o.name.eq_ignore_ascii_case(&m.name))
            }
            _ => false,
        }
    }

    /// `None`: something of the player's own is in the way.
    fn fate(&self, f: &SharedFile, path: &str, bytes: Vec<u8>) -> Option<Fate> {
        let (dir, ..) = unit(&f.path);
        let at = self.base.join(path);
        let Ok(there) = std::fs::read(&at) else {
            // A folder of that name, or a file that can't be read, is.
            let free = !at.exists() && !self.name_taken(&dir, path, &bytes);
            return free.then_some(Fate::Write(bytes));
        };
        let sha = sha256(&there);
        if there == bytes {
            return Some(Fate::Same);
        }
        if self.from_host.contains(&(path.to_lowercase(), sha)) {
            return Some(Fate::Write(bytes));
        }
        let known = self.records.get(&f.path.to_lowercase());
        known
            .filter(|r| r.placed.eq_ignore_ascii_case(path) && r.host == f.sha)
            // (Not one that was his from the start.)
            .filter(|r| r.written.is_some())
            .map(|_| Fate::His)
    }

    /// All files of one unit in the first place where nothing of the
    /// player's own is in the way.
    fn unit(
        &mut self,
        files: &[&SharedFile],
        host: &str,
        out: &mut Placed,
        changes: &mut Vec<Change>,
    ) -> Result<(), String> {
        let (dir, name, end) = unit(&files[0].path);
        // Where it went last time comes first.
        let before = files.iter().find_map(|f| {
            let r = self.records.get(&f.path.to_lowercase())?;
            let (d, n, _) = unit(&r.placed);
            let added = n.get(name.len()..)?;
            (d == dir && n.is_char_boundary(name.len())).then(|| added.to_owned())
        });
        let mut places: Vec<String> = before.into_iter().collect();
        places.push(String::new());
        places.push(format!(" ({host})"));
        places.extend((2..100).map(|n| format!(" ({host} {n})")));
        for added in places {
            // Another of the host's own may have got that name just now.
            let place = format!("{dir}/{name}{added}{end}").to_lowercase();
            if self.given.contains(&place) {
                continue;
            }
            let mut fates = Vec::new();
            for f in files {
                let (path, bytes) = self.wanted(f, &added)?;
                files::check_placed(&path)?;
                match self.fate(f, &path, bytes) {
                    Some(fate) => fates.push((*f, path, fate)),
                    None => break,
                }
            }
            if fates.len() < files.len() {
                continue;
            }
            self.given.insert(place);
            if !added.is_empty() {
                let key = format!("{dir}/{name}");
                // Worth telling once.
                let new = |f: &(_, String, Fate)| {
                    matches!(f.2, Fate::Write(_)) && !self.base.join(&f.1).exists()
                };
                if fates.iter().any(new) {
                    out.beside
                        .push((format!("{key}{end}"), format!("{key}{added}{end}")));
                }
                self.moved.0.insert(key.to_lowercase(), added);
            }
            for (f, path, fate) in fates {
                self.settle(f, path, fate, out, changes);
            }
            return Ok(());
        }
        Err(format!("there is no free name for {dir}/{name}"))
    }

    fn settle(
        &mut self,
        f: &SharedFile,
        path: String,
        fate: Fate,
        out: &mut Placed,
        changes: &mut Vec<Change>,
    ) {
        let key = f.path.to_lowercase();
        let low = path.to_lowercase();
        let (what, written) = match fate {
            Fate::His => {
                out.lines.push(format!("{path}: yours, left as it is"));
                return;
            }
            Fate::Same => {
                let sha = sha256(&std::fs::read(self.base.join(&path)).unwrap_or_default());
                let ours = self.from_host.contains(&(low, sha));
                ("the same already", ours.then_some(sha))
            }
            Fate::Write(after) => {
                let before = std::fs::read(self.base.join(&path)).ok();
                let what = if before.is_some() {
                    "brought up to date"
                } else {
                    "new"
                };
                let sha = sha256(&after);
                out.written += 1;
                changes.push(Change {
                    path: path.clone(),
                    before,
                    after,
                });
                (what, Some(sha))
            }
        };
        out.lines.push(format!("{path}: {what}"));
        let r = Record {
            host: f.sha,
            placed: path,
            written,
        };
        self.records.insert(key, r);
    }
}

/// Write everything or nothing.
fn apply(base: &Path, changes: &[Change]) -> Result<(), String> {
    let fail = |path: &str, e: std::io::Error| format!("{path} can't be written ({e})");
    // What an interrupted run left behind.
    for e in std::fs::read_dir(base.join(RECORDS))
        .into_iter()
        .flatten()
        .flatten()
    {
        if e.file_name().to_string_lossy().starts_with(INCOMING) {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
    let temp = base
        .join(RECORDS)
        .join(format!("{INCOMING}{}", std::process::id()));
    let mut made: Vec<PathBuf> = Vec::new();
    let mut done = 0;
    let r = (|| {
        std::fs::create_dir_all(&temp).map_err(|e| fail(RECORDS, e))?;
        // The slow part, and a full disk, before anything is touched.
        for (i, c) in changes.iter().enumerate() {
            std::fs::write(temp.join(i.to_string()), &c.after).map_err(|e| fail(&c.path, e))?;
        }
        for (i, c) in changes.iter().enumerate() {
            let at = base.join(&c.path);
            let mut missing: Vec<PathBuf> = (at.ancestors().skip(1))
                .take_while(|d| !d.exists())
                .map(Path::to_owned)
                .collect();
            missing.reverse();
            for d in missing {
                std::fs::create_dir(&d).map_err(|e| fail(&c.path, e))?;
                made.push(d);
            }
            std::fs::rename(temp.join(i.to_string()), &at).map_err(|e| fail(&c.path, e))?;
            done += 1;
        }
        Ok(())
    })();
    if r.is_err() {
        for c in changes[..done].iter().rev() {
            let at = base.join(&c.path);
            let _ = match &c.before {
                Some(b) => std::fs::write(at, b),
                None => std::fs::remove_file(at),
            };
        }
        for d in made.iter().rev() {
            let _ = std::fs::remove_dir(d);
        }
    }
    let _ = std::fs::remove_dir_all(temp);
    r
}

/// In this order what is named comes before what names it.
const ORDER: [&str; 9] = [
    "conf/",
    "maps/",
    "library/maps/",
    "library/ships/",
    "library/packs/",
    "extended graphics/",
    "library/modes/",
    "arenas/",
    "crates/",
];

/// Put a zone's files (checked before) in the folders below `base`.
pub fn place(base: &Path, from: &From, all: &[SharedFile]) -> Result<Placed, String> {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let (records, from_host) = from.records(base);
    let old = write_records(&from.zone, &from.host, &records).into_bytes();
    let packs = (all.iter())
        .filter_map(|f| {
            let [dir, folder, file] = f.path.split('/').collect::<Vec<_>>()[..] else {
                return None;
            };
            let name = file.rsplit_once('.')?.0;
            (dir == "arenas").then(|| (name.to_lowercase(), folder.to_owned()))
        })
        .collect();
    let mut p = Placing {
        base,
        records,
        from_host,
        moved: Moved::default(),
        packs,
        given: BTreeSet::new(),
    };
    let host = for_file_name(&from.host, "host");
    let mut out = Placed::default();
    let mut changes = Vec::new();
    for start in ORDER {
        let mut units: BTreeMap<String, Vec<&SharedFile>> = BTreeMap::new();
        for f in all.iter().filter(|f| f.path.starts_with(start)) {
            let (dir, name, end) = unit(&f.path);
            let key = format!("{dir}/{name}{end}").to_lowercase();
            units.entry(key).or_default().push(f);
        }
        for files in units.values() {
            p.unit(files, &host, &mut out, &mut changes)?;
        }
    }
    for c in &changes {
        files::check_contents(&c.path, &c.after)?;
    }
    let new_crate = (changes.iter())
        .find(|c| c.path.starts_with("crates/") && c.before.is_none())
        .and_then(|c| Some(c.path["crates/".len()..].rsplit_once('.')?.0.to_lowercase()));
    // With the rest or not at all: what was written, and that the crate
    // waits in Storage Depot, like one just built.
    let text = write_records(&from.zone, &from.host, &p.records).into_bytes();
    // First, so that after a crash in the middle the files that got here are
    // known; and what was known before, for those that didn't.
    let path = from.record_path();
    let earlier = path.replace(".txt", ".before.txt");
    for (path, after) in [(path, text), (earlier.clone(), old)] {
        let before = std::fs::read(base.join(&path)).ok();
        changes.insert(
            0,
            Change {
                path,
                before,
                after,
            },
        );
    }
    if let Some(key) = &new_crate {
        library::store_zone(base, key)?;
    }
    apply(base, &changes)?;
    let _ = std::fs::remove_file(base.join(earlier));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arena_builder::{manage, start_from_pack};
    use crate::lan::testzone::{build, conf, folder, put, shared, tree, BDEG, PICTURE};
    use crate::lan::zone::Zone;
    use crate::library::Library;

    fn dave() -> From {
        From {
            host: "Dave".into(),
            id: "ab12".into(),
            zone: "warzone night".into(),
        }
    }

    fn put_all(base: &Path, files: &[SharedFile]) -> Placed {
        place(base, &dave(), files).unwrap()
    }

    fn sent(files: &[SharedFile]) -> BTreeMap<String, Vec<u8>> {
        (files.iter())
            .map(|f| (f.path.clone(), f.data.to_vec()))
            .collect()
    }

    /// Everything in `base` reads, and the zone `key` in it plays: also
    /// when it is shared from here in turn. Its files.
    fn sound(base: &Path, key: &str) -> Vec<String> {
        for (path, bytes) in tree(base) {
            files::check_contents(&path, &bytes).unwrap();
        }
        assert!(pack::list(base).iter().all(|p| p.problem.is_none()));
        let (files, notes) = files::collect(base, key).unwrap();
        assert_eq!(notes, [""; 0]);
        let mut paths: Vec<String> = files.iter().map(|f| f.path.clone()).collect();
        paths.sort();
        let z = Zone::own(files).unwrap();
        for i in 0..z.arenas().len() {
            z.host(i).unwrap();
        }
        paths
    }

    #[test]
    fn an_empty_folder_becomes_the_hosts() {
        let (a, b) = (folder("host"), folder("guest"));
        build(&a);
        let files = shared(&a);
        let p = put_all(&b, &files);
        assert_eq!((p.written, p.beside.len()), (files.len(), 0));
        assert_eq!(tree(&b), sent(&files));
        assert_eq!(
            tree(&a).keys().collect::<Vec<_>>(),
            tree(&b).keys().collect::<Vec<_>>()
        );
        sound(&b, "warzone night");
        // It waits in Storage Depot, not on Local Zones.
        let (lib, msgs) = Library::load_from(&b);
        assert_eq!(msgs, [""; 0]);
        assert!(lib.zone_files.contains_key("warzone night"));
        assert!(lib.removed.contains("warzone night"));
        // The builders open it, and find the files it was made from.
        let s = start_from_pack(&b.join("arenas/My Duel/My Duel.arena")).unwrap();
        assert!(b.join(&s.from[0]).is_file() && b.join(&s.from[2]).is_file());
        assert!(b.join("maps").join(&s.from[1]).is_file());

        // The next time there is nothing to download or to write.
        let want: Vec<_> = files.iter().map(|f| (f.path.clone(), f.sha)).collect();
        assert!(have(&b, &dave(), &want).iter().all(Option::is_some));
        let before = tree(&b);
        let p = put_all(&b, &files);
        assert_eq!((p.written, tree(&b)), (0, before));
        // Deployed there meanwhile, it stays so.
        library::set_removed(&b, "warzone night", false).unwrap();
        put_all(&b, &files);
        assert!(!library::removed_zones(&b).contains("warzone night"));
        for d in [a, b] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    /// Each row of the design's table, for a settings file.
    #[test]
    fn coming_back_later() {
        let (a, b) = (folder("host2"), folder("guest2"));
        build(&a);
        let first = shared(&a);
        put_all(&b, &first);
        let at = |f: &str| std::fs::read(b.join("conf").join(f)).ok();
        let new = |t: &str| conf(t).into_bytes();

        // The host changed it, the player didn't: brought up to date.
        put(&a, "conf/pub/pub.conf", &new("two"));
        let p = put_all(&b, &shared(&a));
        assert_eq!((p.written, at("pub/pub.conf")), (1, Some(new("two"))));

        // The player changed it, the host didn't: left alone.
        put(&b, "conf/pub/pub.conf", &new("mine"));
        let p = put_all(&b, &shared(&a));
        assert_eq!((p.written, p.beside.len()), (0, 0));
        assert_eq!(at("pub/pub.conf"), Some(new("mine")));

        // Both changed it: the host's goes beside, and is what counts.
        put(&a, "conf/pub/pub.conf", &new("three"));
        let p = put_all(&b, &shared(&a));
        let beside = ("conf/pub".to_owned(), "conf/pub (Dave)".to_owned());
        assert_eq!(p.beside, [beside]);
        assert_eq!(at("pub/pub.conf"), Some(new("mine")));
        assert_eq!(at("pub (Dave)/pub.conf"), Some(new("three")));
        let s = start_from_pack(&b.join("arenas/My Duel/My Duel.arena")).unwrap();
        assert_eq!(s.from[0], "conf/pub (Dave)/pub.conf");
        assert!(s.mode_text.contains("settings folder = pub (Dave)"));
        sound(&b, "warzone night");

        // That one is kept up to date from now on...
        put(&a, "conf/pub/pub.conf", &new("four"));
        put_all(&b, &shared(&a));
        assert_eq!(at("pub (Dave)/pub.conf"), Some(new("four")));
        // ... until the player changes it too.
        put(&b, "conf/pub (Dave)/pub.conf", &new("mine 2"));
        put(&a, "conf/pub/pub.conf", &new("five"));
        put_all(&b, &shared(&a));
        assert_eq!(at("pub/pub.conf"), Some(new("mine")));
        assert_eq!(at("pub (Dave)/pub.conf"), Some(new("mine 2")));
        assert_eq!(at("pub (Dave 2)/pub.conf"), Some(new("five")));
        let p = put_all(&b, &shared(&a));
        assert_eq!(p.written, 0);
        // Deleted here: it comes back.
        std::fs::remove_dir_all(b.join("conf/pub (Dave 2)")).unwrap();
        put_all(&b, &shared(&a));
        assert_eq!(at("pub (Dave 2)/pub.conf"), Some(new("five")));
        sound(&b, "warzone night");
        for d in [a, b] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    /// The player has something else under every single name.
    #[test]
    fn keep_both_everywhere() {
        let (a, b) = (folder("host3"), folder("guest3"));
        build(&a);
        build(&b);
        put(&b, "conf/pub/pub.conf", conf("mine").as_bytes());
        put(
            &b,
            "maps/bd/bdeg.lvl",
            include_bytes!("../../../../assets/maps/svs.lvl"),
        );
        put(
            &b,
            "extended graphics/red/won.png",
            &[PICTURE, b"x"].concat(),
        );
        put(&b, "library/packs/night/0w.png", &[PICTURE, b"x"].concat());
        for f in [
            "library/modes/My Duel.mode",
            "library/modes/Night Turf.mode",
        ] {
            let t = std::fs::read_to_string(b.join(f)).unwrap();
            put(&b, f, format!("; mine\n{t}").as_bytes());
        }
        let mine = tree(&b);
        let files = shared(&a);
        let p = put_all(&b, &files);
        let after = tree(&b);
        for (path, bytes) in &mine {
            assert_eq!(after.get(path), Some(bytes), "{path} is untouched");
        }
        assert_eq!(p.beside.len(), 9, "{:?}", p.beside);
        assert_eq!(after.len(), 2 * mine.len());
        for new in [
            "conf/pub (Dave)/pub.conf",
            "maps/bd (Dave)/bdeg.lvl",
            "extended graphics/red (Dave)/won.png",
            "library/packs/night (Dave)/pack.txt",
            "library/modes/My Duel (Dave).mode",
            "arenas/My Duel (Dave)/My Duel (Dave).arena",
            "crates/Warzone Night (Dave).crate",
        ] {
            assert!(after.contains_key(new), "{new}");
        }
        // Everything new names only new things: shared from here in turn,
        // exactly those files belong to it.
        let news: Vec<String> = (after.keys())
            .filter(|p| !mine.contains_key(*p))
            .cloned()
            .collect();
        assert_eq!(sound(&b, "warzone night (dave)"), news);
        // The graphics came along, also the older pack's, which hung on the
        // map's folder.
        let s = start_from_pack(&b.join("arenas/Night Turf (Dave)/Night Turf (Dave).arena"));
        let s = s.unwrap();
        let list = s.assignments.unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].1, "red (Dave)/flag.png");
        assert!(s.extended.contains_key("red (Dave)/flag.png"));
        let mode = modes::parse(&s.mode_text).unwrap();
        assert_eq!(mode.name, "Night Turf (Dave)");
        assert_eq!(mode.graphics.as_deref(), Some("night (dave)"));
        assert_eq!(s.graphics.unwrap().0, "night (dave)");
        assert_eq!(mode.graphics_for("bd (Dave)/tw.lvl").len(), 1);

        // Once more: nothing new. Then the host changes something small.
        assert_eq!(put_all(&b, &files).written, 0);
        assert_eq!(tree(&b), after);
        put(
            &a,
            "extended graphics/red/won.png",
            &[PICTURE, b"y"].concat(),
        );
        let p = put_all(&b, &shared(&a));
        assert_eq!(p.written, 1, "{:?}", p.lines);
        for d in [a, b] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    /// A file that was the player's own from the start stays his, even
    /// when it was the same as the host's for a while.
    #[test]
    fn the_same_by_chance_is_still_the_players() {
        let (a, b) = (folder("host4"), folder("guest4"));
        build(&a);
        put(&b, "conf/pub/pub.conf", conf("Dave's").as_bytes());
        put(&b, "conf/pub/other.conf", b"; mine");
        put_all(&b, &shared(&a));
        put(&a, "conf/pub/pub.conf", conf("new").as_bytes());
        put_all(&b, &shared(&a));
        let at = |f: &str| std::fs::read_to_string(b.join(f)).unwrap();
        assert_eq!(at("conf/pub/pub.conf"), conf("Dave's"));
        assert_eq!(at("conf/pub (Dave)/pub.conf"), conf("new"));
        // Two zones of one host share what they have in common.
        let other = From {
            zone: "second".into(),
            ..dave()
        };
        put(&a, "conf/pub/pub.conf", conf("newer").as_bytes());
        place(&b, &other, &shared(&a)).unwrap();
        put(&a, "conf/pub/pub.conf", conf("newest").as_bytes());
        put_all(&b, &shared(&a));
        assert_eq!(at("conf/pub (Dave)/pub.conf"), conf("newest"));
        // Another host's are his own.
        let ann = From {
            host: "../Ann:".into(),
            id: "99".into(),
            zone: "x/..\\y".into(),
        };
        put(&a, "conf/pub/pub.conf", conf("Ann's").as_bytes());
        place(&b, &ann, &shared(&a)).unwrap();
        assert_eq!(at("conf/pub (Dave)/pub.conf"), conf("newest"));
        assert_eq!(at("conf/pub (Ann)/pub.conf"), conf("Ann's"));
        assert!(b.join("lan-downloads/99-xy.txt").is_file());
        for d in [a, b] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    /// Names count too where things are told apart by name.
    #[test]
    fn a_pack_or_mode_of_the_same_name_elsewhere() {
        let (a, b, c) = (folder("host5"), folder("guest5"), folder("other5"));
        build(&a);
        build(&c);
        let own = std::fs::read(c.join("arenas/My Duel/My Duel.arena")).unwrap();
        put(&b, "arenas/all mine/my duel.arena", &own);
        put(
            &b,
            "library/modes/x.mode",
            b"name = night turf\nkind = none\n",
        );
        put_all(&b, &shared(&a));
        let after = tree(&b);
        assert!(after.contains_key("arenas/My Duel (Dave)/My Duel (Dave).arena"));
        assert!(after.contains_key("library/modes/Night Turf (Dave).mode"));
        assert!(after.contains_key("library/modes/My Duel.mode"));
        assert_eq!(after["arenas/all mine/my duel.arena"], own);
        // Saving the player's own pack doesn't reach into the host's zone.
        let zone = after["crates/Warzone Night.crate"].clone();
        let mut p = pack::read_bytes(&own).unwrap();
        p.settings = conf("changed");
        manage::save(&b, &b.join("arenas/all mine/my duel.arena"), &p).unwrap();
        assert_eq!(tree(&b)["crates/Warzone Night.crate"], zone);
        for d in [a, b, c] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    #[test]
    fn all_or_nothing() {
        let (a, b) = (folder("host6"), folder("guest6"));
        build(&a);
        put(&b, "conf/mine/mine.conf", b"; mine");
        // A file stands where a folder must go.
        put(&b, "maps", b"in the way");
        let before = tree(&b);
        let e = place(&b, &dave(), &shared(&a)).unwrap_err();
        assert!(e.contains("maps"), "{e}");
        assert_eq!(tree(&b), before);
        assert!(!b.join("conf/pub").exists() && !b.join("library").exists());
        let left = std::fs::read_dir(b.join(RECORDS)).map_or(0, |d| d.count());
        assert_eq!(left, 0, "nothing of it is remembered");
        std::fs::remove_file(b.join("maps")).unwrap();
        assert_eq!(put_all(&b, &shared(&a)).beside.len(), 0);
        for d in [a, b] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    #[test]
    fn records_survive_and_nonsense_in_them_is_ignored() {
        let mut all = Records::new();
        for (i, written) in [Some([7; 32]), None].into_iter().enumerate() {
            let r = Record {
                host: [i as u8; 32],
                placed: format!("conf/a{i} (Dave)/x.conf"),
                written,
            };
            all.insert(format!("conf/a{i}/x.conf"), r);
        }
        let text = write_records("z", "Dave", &all);
        assert_eq!(read_records(&text), all);
        let bad = text.replace("conf/a0 (Dave)/x.conf", "../../x.conf");
        assert_eq!(read_records(&bad).len(), 1);
        assert_eq!(read_records("a\tb\nxx\u{e9}\t\t\t\n").len(), 0);
    }

    #[test]
    fn an_older_crate_names_what_it_got() {
        let (a, b) = (folder("host7"), folder("guest7"));
        let text = "name = Mine\r\nmap = big\r\nships = svs\r\nmode = turf\r\nbots =\r\n\r\n\
                    [Lineup]\r\nmode = x\r\n";
        put(&a, "crates/mine.crate", text.as_bytes());
        put(&a, "library/maps/big.lvl", BDEG);
        let mode = b"name = Turf\nkind = none\n";
        put(&a, "library/modes/turf.mode", mode);
        put(
            &b,
            "library/maps/big.lvl",
            include_bytes!("../../../../assets/maps/svs.lvl"),
        );
        put(&b, "library/modes/turf.mode", b"name = Mine\nkind = none\n");
        let (files, _) = files::collect(&a, "mine").unwrap();
        put_all(&b, &files);
        let got = String::from_utf8(tree(&b)["crates/mine.crate"].clone()).unwrap();
        let want = text
            .replace("map = big", "map = big (dave)")
            .replace("mode = turf", "mode = turf (dave)");
        assert_eq!(got, want);
        let (lib, _) = Library::load_from(&b);
        let c = zonecrate::parse(&got).unwrap();
        assert!(lib.maps[&c.map] == BDEG && lib.modes[&c.mode].contains("Turf (Dave)"));
        for d in [a, b] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    /// The host's things never take the place of the game's own, nor of a
    /// picture pack the player has in another form.
    #[test]
    fn built_in_things_stay() {
        let (a, b) = (folder("host8"), folder("guest8"));
        put(
            &a,
            "crates/mine.crate",
            b"name = M\nmap = svs\nships = svs\nmode = turf\n",
        );
        put(&a, "library/ships/svs.conf", conf("Dave's").as_bytes());
        let mode = include_str!("../../../../assets/modes/trench-turf.mode");
        let mode = mode.replace("graphics = trench", "graphics = night");
        put(&a, "library/modes/turf.mode", mode.as_bytes());
        let lvz = include_bytes!("../../../../assets/packs/trench-source/cntrtimer.lvz");
        put(&a, "library/packs/night.lvz", lvz);
        put(&b, "library/packs/night/pack.txt", b"");
        let (files, _) = files::collect(&a, "mine").unwrap();
        assert_eq!(files.len(), 4);
        put_all(&b, &files);
        let after = tree(&b);
        assert!(after.contains_key("library/ships/svs (Dave).conf"));
        assert!(!after.contains_key("library/ships/svs.conf"));
        assert!(after.contains_key("library/packs/night (Dave).lvz"));
        let text = String::from_utf8_lossy(&after["crates/mine.crate"]).into_owned();
        assert!(text.contains("ships = svs (dave)"), "{text}");
        let written = put_all(&b, &files).written;
        assert_eq!(written, 0);
        for d in [a, b] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    /// The host has things from another Dave himself.
    #[test]
    fn two_folders_never_become_one() {
        let b = folder("guest9");
        put(&b, "conf/pub/pub.conf", b"; mine");
        let file = |p: &str, t: &str| SharedFile::new(p.into(), t.into());
        let files = [
            file(
                "crates/x.crate",
                "name = X\nmap = svs\nships = svs\nmode = none\n",
            ),
            file("conf/pub/pub.conf", "; one"),
            file("conf/pub (Dave)/pub.conf", "; two"),
            file(&format!("conf/{}/pub.conf", "n".repeat(155)), "; long"),
        ];
        put(&b, &format!("conf/{}/pub.conf", "n".repeat(155)), b"; mine");
        let p = put_all(&b, &files);
        assert_eq!(p.beside.len(), 3, "{:?}", p.beside);
        let after: BTreeSet<Vec<u8>> = tree(&b).into_values().collect();
        for t in ["; mine", "; one", "; two", "; long"] {
            assert!(after.contains(t.as_bytes()), "{t}");
        }
        assert_eq!(put_all(&b, &files).written, 0);
        let _ = std::fs::remove_dir_all(b);
    }

    /// The game was closed or crashed in the middle of placing.
    #[test]
    fn after_a_crash_the_files_are_still_known() {
        let (a, b) = (folder("host10"), folder("guest10"));
        build(&a);
        put_all(&b, &shared(&a));
        let old = std::fs::read(b.join(dave().record_path())).unwrap();
        let was = tree(&b);
        put(&a, "conf/pub/pub.conf", conf("two").as_bytes());
        put(
            &a,
            "library/modes/My Duel.mode",
            b"name = My Duel\nkind = none\n",
        );
        put_all(&b, &shared(&a));
        // As if only the records and one of the files had been written.
        put(
            &b,
            &dave().record_path().replace(".txt", ".before.txt"),
            &old,
        );
        put(&b, "lan-downloads/incoming-1/0", b"left");
        put(
            &b,
            "library/modes/My Duel.mode",
            &was["library/modes/My Duel.mode"],
        );
        let p = put_all(&b, &shared(&a));
        assert_eq!((p.written, p.beside.len()), (1, 0), "{:?}", p.lines);
        assert_eq!(tree(&b), sent(&shared(&a)));
        let left = std::fs::read_dir(b.join(RECORDS)).unwrap().count();
        assert_eq!(left, 1);
        for d in [a, b] {
            let _ = std::fs::remove_dir_all(d);
        }
    }
}
