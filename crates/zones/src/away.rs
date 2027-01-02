//! A zone, or a directory, on a server: the folder that is made for it on
//! the owner's PC, and what the server program does with it there.
//!
//! The folder holds the program, `made.txt` (what it is), start and stop
//! scripts and `from home/<number>/`: the hosted zone's own folder as it was
//! ([`crate::hosted`]). At its first start the program takes that in, to
//! `data/`. Whatever is uploaded later, records, settings and keys on the
//! server stay ([`take_in`]).

use crate::beacon::ENDING;
use crate::freeze_log::event;
use crate::hosted::{hex, id_of, lock, plain, write_whole, FOLDER};
use net::cert::{sha256, Fingerprint};
use net::player::Id;
use std::path::{Path, PathBuf};

/// The server programs lie in this folder beside Zone Host.
pub const SERVER_FILES: &str = "server files";
/// The folders made for servers go in this one, beside the game.
pub const SERVERS: &str = "servers";
const MADE: &str = "made.txt";
const FROM: &str = "from home";
/// Of what is in there: size and hash of each file.
const LIST: &str = "list.txt";
/// In the server's data: which upload it came from.
const TAKEN: &str = "taken.txt";
/// In the server's data: it lives at its owner's home again.
const GONE: &str = "went home.txt";
/// In the zone's folder at home: it lives on a server.
const AWAY: &str = "away.txt";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum System {
    Linux,
    Windows,
}

impl System {
    pub fn program(self) -> &'static str {
        match self {
            System::Linux => "subspace-eternal-server",
            System::Windows => "subspace-eternal-server.exe",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            System::Linux => "Linux",
            System::Windows => "Windows",
        }
    }

    fn here() -> System {
        if cfg!(windows) {
            System::Windows
        } else {
            System::Linux
        }
    }

    /// The server program for it, as it came with this one.
    pub fn find_program(self) -> Result<PathBuf, String> {
        let dir = crate::bot_files::program_dir();
        let mut at = vec![dir.join(SERVER_FILES).join(self.program())];
        if self == System::here() {
            // (As it is built.)
            at.push(dir.join(self.program()));
        }
        at.into_iter().find(|p| p.is_file()).ok_or(format!(
            "The server program for {} is missing: it belongs in the folder \"{SERVER_FILES}\" \
             next to this program. Unzip the whole download again.",
            self.name()
        ))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Zone,
    Directory,
}

/// What a folder is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Made {
    pub kind: Kind,
    /// Another one each time a folder is made.
    pub upload: String,
    /// Its folder in the data: a zone's number.
    pub folder: String,
    /// To be read by people.
    pub name: String,
    /// The key its owner controls it with (none for a directory).
    pub owner: Option<Id>,
    /// What comes from home counts, whatever the server has.
    pub replace: bool,
    /// The settings from home count, not only the port. (A directory's always
    /// do.)
    pub settings: bool,
}

/// Safe as the name of one folder.
fn good_folder(s: &str) -> bool {
    let ok = |c: char| c.is_ascii_alphanumeric() || c == '-';
    (1..=64).contains(&s.len()) && s.chars().all(ok)
}

impl Made {
    pub fn new(kind: Kind, folder: &str, name: &str, owner: Option<Id>) -> Result<Made, String> {
        Ok(Made {
            kind,
            upload: hex(&net::player::random()?[..16]),
            folder: folder.to_owned(),
            name: name.to_owned(),
            owner,
            replace: false,
            settings: false,
        })
    }

    fn text(&self) -> String {
        let kind = match self.kind {
            Kind::Zone => "zone",
            Kind::Directory => "directory",
        };
        let mut out = format!(
            "; What this folder is (Subspace Eternal). Don't change this file.\nkind = {kind}\nname = \
             {}\nfolder = {}\nupload = {}\n",
            plain(&self.name, 64),
            self.folder,
            self.upload
        );
        if self.replace {
            out += "replace = yes\n";
        }
        if self.settings {
            out += "settings = yes\n";
        }
        if let Some(o) = &self.owner {
            out += &format!("owner = {}\n", hex(o));
        }
        out
    }

    pub fn open(root: &Path) -> Result<Made, String> {
        let no = || {
            "This isn't a whole server folder: upload it again, with everything in it.".to_owned()
        };
        let text = std::fs::read_to_string(root.join(MADE)).map_err(|_| no())?;
        let get = |k: &str| {
            let mut all = text.lines().filter_map(|l| l.split_once('='));
            all.find(|l| l.0.trim() == k).map(|l| l.1.trim().to_owned())
        };
        let kind = match get("kind").as_deref() {
            Some("zone") => Kind::Zone,
            Some("directory") => Kind::Directory,
            _ => return Err(no()),
        };
        let m = Made {
            kind,
            upload: get("upload").ok_or_else(no)?,
            folder: get("folder").ok_or_else(no)?,
            name: get("name").unwrap_or_default(),
            owner: get("owner").as_deref().and_then(id_of),
            replace: get("replace").as_deref() == Some("yes"),
            settings: get("settings").as_deref() == Some("yes"),
        };
        let whole = good_folder(&m.upload)
            && good_folder(&m.folder)
            && (kind == Kind::Directory || m.owner.is_some());
        whole.then_some(m).ok_or_else(no)
    }

    /// Where the server keeps it.
    pub fn dir(&self, root: &Path) -> PathBuf {
        let data = root.join("data");
        match self.kind {
            Kind::Zone => data.join(FOLDER).join(&self.folder),
            Kind::Directory => data.join("directory"),
        }
    }
}

/// Files that belong to one computer, or to nobody.
fn stays(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    let ends = |e: &str| name.ends_with(e);
    [AWAY, TAKEN, GONE, "lock"].contains(&name)
        || ends(".lock")
        || ends(".part")
        || name == "zone.before"
}

/// The files in `dir` that make up what it holds, with `/` between folders.
pub(crate) fn files_of(dir: &Path) -> Result<Vec<String>, String> {
    fn go(dir: &Path, before: &str, out: &mut Vec<String>) -> std::io::Result<()> {
        for e in std::fs::read_dir(dir)? {
            let e = e?;
            let name = format!("{before}{}", e.file_name().to_string_lossy());
            let kind = e.file_type()?;
            if kind.is_dir() {
                go(&e.path(), &format!("{name}/"), out)?;
            } else if kind.is_file() && !stays(&name) {
                out.push(name);
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    go(dir, "", &mut out).map_err(|e| format!("{} can't be read ({e})", dir.display()))?;
    out.sort();
    Ok(out)
}

/// Only for the one who runs the server.
fn close_to_others(dir: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
    }
    let _ = dir;
}

fn script(text: &str, tag: &str, crlf: bool) -> Vec<u8> {
    let t = text.replace("\r\n", "\n").replace("@TAG@", tag);
    let t = if crlf { t.replace('\n', "\r\n") } else { t };
    t.into_bytes()
}

fn read_me(m: &Made, sys: System, port: u16) -> String {
    let what = match m.kind {
        Kind::Zone => "zone",
        Kind::Directory => "directory",
    };
    let start = match sys {
        System::Linux => {
            "1. Copy this whole folder to the server. (On a Windows PC the free program WinSCP does\n   \
             that: it shows your PC on the left and the server on the right.)\n2. Open the server's \
             command line: on your PC press the Windows key, type cmd, press\n   Enter, and type:  \
             \x20                   ssh root@ADDRESS\n   (the server's address; it asks for the \
             server's password, which doesn't show)\n3. Go into the folder, as it is called there:  \
             \x20cd FOLDER\n   and start it:                           sh start.sh\n   It starts \
             now, and by itself whenever the server starts.\n"
        }
        System::Windows => {
            "1. Copy this whole folder to the other computer.\n2. There, double-click start.cmd and \
             press Yes when Windows asks.\n3. It starts now, and by itself whenever that computer \
             starts.\n"
        }
    };
    let stop = match sys {
        System::Linux => "sh stop.sh",
        System::Windows => "stop.cmd",
    };
    let then = match m.kind {
        Kind::Zone => {
            "THAT IS ALL\nThe zone runs by itself now, with the settings it had when this folder was made.\nYour \
             PC can be off.\n\nIF YOU LIKE\nYou can also look after it from your PC: Zone Host, choose \
             this zone, type the\nserver's address, [Connect to my server]."
        }
        Kind::Directory => {
            "Zone owners and players then type the server's address as the directory's address.\nTo \
             change its settings: change them in Directory Database Host on your PC, make this folder\nagain \
             and copy it over the old one. The pilots on the server stay."
        }
    };
    format!(
        "THE {} \"{}\", FOR A SERVER WITH {}\n\nIt runs without a window on a rented or any other \
         computer.\n\n{start}4. If it can't be reached, the server's provider may have a firewall of \
         its own: on his\n   website, let port {port}, kind UDP, through.\n\n{then}\n\nTO STOP \
         IT\n{stop}\n\nA NEWER VERSION\nStop it, copy the newly made folder over this one, start it. \
         The records in \"data\"\nstay. Don't delete \"data\".\n\nKEEP THIS FOLDER TO YOURSELF\nIt \
         holds the {what}'s own key: whoever has that can pretend to be your {what}.\nDelete it from \
         your PC once it is on the server.\n",
        what.to_uppercase(),
        m.name,
        sys.name().to_uppercase()
    )
}

/// Letters every computer takes.
fn simple(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    let out: String = out.trim_end_matches('-').chars().take(40).collect();
    if out.is_empty() {
        "server".into()
    } else {
        out
    }
}

/// Make the folder in `at`, from what is in `home`, which mustn't run.
/// Tells where it is.
pub fn make(
    at: &Path,
    sys: System,
    program: &Path,
    m: &Made,
    home: &Path,
    port: u16,
) -> Result<PathBuf, String> {
    let _lock = lock(home)?;
    let fail = |e: std::io::Error| format!("The folder can't be made ({e}).");
    let base = match (m.kind, sys) {
        // (As the download for Linux servers.)
        (Kind::Directory, System::Linux) => "subspace-eternal-directory".to_owned(),
        (Kind::Directory, System::Windows) => "subspace-eternal-directory-windows".to_owned(),
        (Kind::Zone, _) => format!("{}-{}", simple(&m.name), sys.name().to_lowercase()),
    };
    // One made before is replaced, unless it is in use where it lies.
    let mut to = at.join(&base);
    let mut n = 2;
    while to.exists() && (to.join("data").exists() || !to.join(MADE).is_file()) {
        to = at.join(format!("{base}-{n}"));
        n += 1;
    }
    let part = at.join(format!("{base}.part"));
    let _ = std::fs::remove_dir_all(&part);
    let from = part.join(FROM).join(&m.upload);
    std::fs::create_dir_all(&from).map_err(fail)?;
    close_to_others(&part);
    let mut list = String::new();
    for f in files_of(home)? {
        let data = std::fs::read(home.join(&f)).map_err(fail)?;
        list += &format!("{} {} {f}\n", hex(&sha256(&data)), data.len());
        write_by_kind(&from.join(&f), &data)?;
    }
    write_whole(&from.join(LIST), list.as_bytes())?;
    std::fs::copy(program, part.join(sys.program())).map_err(fail)?;
    let tag = &hex(&sha256(m.folder.as_bytes()))[..8];
    let put =
        |name: &str, text: &str, crlf| write_whole(&part.join(name), &script(text, tag, crlf));
    match sys {
        System::Linux => {
            put("start.sh", include_str!("away/start.sh"), false)?;
            put("stop.sh", include_str!("away/stop.sh"), false)?;
        }
        System::Windows => {
            put("start.cmd", include_str!("away/start.cmd"), true)?;
            put("stop.cmd", include_str!("away/stop.cmd"), true)?;
            put("server.ps1", include_str!("away/server.ps1"), true)?;
        }
    }
    // (Read on Windows, wherever it goes.)
    put("START HERE.txt", &read_me(m, sys, port), true)?;
    // Last: without it the folder isn't one.
    write_whole(&part.join(MADE), m.text().as_bytes())?;
    if to.exists() {
        std::fs::remove_dir_all(&to).map_err(fail)?;
    }
    std::fs::rename(&part, &to).map_err(fail)?;
    event(format_args!(
        "made a server folder for {}: {}",
        sys.name(),
        to.display()
    ));
    Ok(to)
}

/// Keys and passwords are only for the one who runs the server.
pub(crate) fn write_by_kind(path: &Path, data: &[u8]) -> Result<(), String> {
    let secret = path.extension().is_some_and(|e| e == "key")
        || path.file_name().is_some_and(|n| n == "mail.txt");
    if secret {
        net::files::write_private(path, data)
    } else {
        write_whole(path, data)
    }
}

/// On the server itself: a folder that holds nothing yet becomes a directory's
/// (`put` makes what it needs in the folder it is given).
pub fn begin_directory(
    root: &Path,
    name: &str,
    put: impl FnOnce(&Path) -> Result<(), String>,
) -> Result<Made, String> {
    if root.join(MADE).exists() || root.join("data").exists() {
        return Err("There is something in this folder already: it stays as it is.".into());
    }
    let m = Made::new(Kind::Directory, "directory", name, None)?;
    let dir = m.dir(root);
    std::fs::create_dir_all(&dir).map_err(|e| format!("The folder can't be made ({e})."))?;
    close_to_others(&root.join("data"));
    put(&dir)?;
    write_whole(&dir.join(TAKEN), m.upload.as_bytes())?;
    // Last: without it the folder isn't one.
    write_whole(&root.join(MADE), m.text().as_bytes())?;
    Ok(m)
}

/// What came from home, if all of it is there.
fn whole(from: &Path) -> Result<Vec<String>, String> {
    let no = |f: &str| {
        format!(
            "The upload isn't whole ({f}). Copy the whole folder to the server again, then start \
             it again."
        )
    };
    let list = std::fs::read_to_string(from.join(LIST)).map_err(|_| no(LIST))?;
    let mut out = Vec::new();
    for l in list.lines() {
        let mut p = l.splitn(3, ' ');
        let (Some(sha), Some(size), Some(f)) = (p.next(), p.next(), p.next()) else {
            return Err(no(LIST));
        };
        if !crate::home::good_path(f) {
            return Err(no(LIST));
        }
        let data = std::fs::read(from.join(f)).map_err(|_| no(f))?;
        if data.len().to_string() != size || hex(&sha256(&data)) != sha {
            return Err(no(f));
        }
        out.push(f.to_owned());
    }
    Ok(out)
}

/// On the server: it was brought home, and nothing new came since.
pub fn is_gone(root: &Path, m: &Made) -> bool {
    let dir = m.dir(root);
    let taken = std::fs::read_to_string(dir.join(TAKEN)).unwrap_or_default();
    dir.join(GONE).is_file() && taken.trim() == m.upload
}

/// On the server, before each start: what was uploaded goes where it is
/// used, once. Gives the folder to run, and what its owner should know.
pub fn take_in(root: &Path, m: &Made) -> Result<(PathBuf, Option<String>), String> {
    let dir = m.dir(root);
    let from = root.join(FROM).join(&m.upload);
    let there = dir.join("server.key").is_file();
    let gone = dir.join(GONE).is_file();
    let taken = std::fs::read_to_string(dir.join(TAKEN)).unwrap_or_default();
    if there && taken.trim() == m.upload {
        clean(&from);
        return Ok((dir, None));
    }
    let files = match whole(&from) {
        Ok(f) => f,
        // (Perhaps it is still being copied.)
        Err(e) if there && !gone => {
            let say = format!("{e} Until then it runs as before.");
            return Ok((dir, Some(say)));
        }
        Err(e) => return Err(e),
    };
    if m.kind == Kind::Directory && there && !gone && is_pfrs(&from) != is_pfrs(&dir) {
        let (new, here) = match is_pfrs(&dir) {
            true => ("directory", "PFRS"),
            false => ("PFRS", "directory"),
        };
        let say = format!(
            "The files copied here are those of a {new}, but this is the folder of a {here}. They \
             aren't used: the {here} stays as it is. Copy the {new} into a folder of its own and \
             start it there."
        );
        // Said once. (While another server runs here, it is said again.)
        if let Ok(_lock) = lock(&dir) {
            write_whole(&dir.join(TAKEN), m.upload.as_bytes())?;
        }
        return Ok((dir, Some(say)));
    }
    let fail = |e: std::io::Error| format!("The upload can't be taken in ({e}).");
    if there && !gone && !m.replace {
        // It lives here already: only what a new folder is made for.
        let _lock = lock(&dir)?;
        let beacon = format!("zone.{ENDING}");
        let new: &[&str] = match m.kind {
            Kind::Zone => &[&beacon],
            Kind::Directory => &["directory.txt", "mail.txt"],
        };
        for f in &files {
            if new.contains(&&f[..]) {
                let data = std::fs::read(from.join(f)).map_err(fail)?;
                write_by_kind(&dir.join(f), &data)?;
            }
        }
        if m.kind == Kind::Zone {
            let new = net::veil::read_text(&from.join("zone.txt"), Default::default())
                .unwrap_or_default();
            let old =
                net::veil::read_text(&dir.join("zone.txt"), Default::default()).unwrap_or_default();
            let now = settings_now(&old, &new, m.settings);
            net::veil::write(&dir.join("zone.txt"), Default::default(), now.as_bytes())?;
        }
        if m.kind == Kind::Directory && !files.iter().any(|f| f == "mail.txt") {
            let _ = std::fs::remove_file(dir.join("mail.txt"));
        }
        if identity(&from) != identity(&dir) {
            event("the upload has another key than what runs here: the one here stays");
        }
        event("took in an upload: records, settings and keys here stay");
    } else {
        let part = dir.with_extension("coming");
        let _ = std::fs::remove_dir_all(&part);
        std::fs::create_dir_all(&part).map_err(fail)?;
        close_to_others(&root.join("data"));
        for f in &files {
            let data = std::fs::read(from.join(f)).map_err(fail)?;
            write_by_kind(&part.join(f), &data)?;
        }
        if dir.exists() {
            put_aside(&dir, &root.join("data").join("old"))?;
        }
        std::fs::rename(&part, &dir).map_err(fail)?;
        event(format_args!("took in {} files from home", files.len()));
    }
    write_whole(&dir.join(TAKEN), m.upload.as_bytes())?;
    clean(&from);
    Ok((dir, None))
}

/// Whether the files of a directory in `dir` are those of a PFRS: that is one
/// without a list of zones (`directory::Settings`).
fn is_pfrs(dir: &Path) -> bool {
    let t = net::veil::read_text(&dir.join("directory.txt"), Default::default());
    (t.unwrap_or_default()
        .lines()
        .filter_map(|l| l.split_once('=')))
    .any(|(k, v)| k.trim() == "zones" && v.trim() == "no")
}

/// The server's settings `old` after an upload with `new`: only the port of
/// that, or all of it. Who was made an owner on the server stays one.
fn settings_now(old: &str, new: &str, all: bool) -> String {
    let is = |l: &&str, key| l.split_once('=').is_some_and(|(k, _)| k.trim() == key);
    let port = |l: &&str| is(l, "port");
    let lines: Vec<&str> = if all {
        let more = old
            .lines()
            .filter(|l| is(l, "owner") && !new.lines().any(|n| n == *l));
        more.chain(new.lines()).collect()
    } else {
        // (Before the first arena.)
        match new.lines().find(port) {
            Some(p) => std::iter::once(p)
                .chain(old.lines().filter(|l| !port(l)))
                .collect(),
            None => old.lines().collect(),
        }
    };
    lines.iter().map(|l| format!("{l}\n")).collect()
}

/// The upload is used up (it holds the keys once more). Another one, which
/// may just be arriving, stays.
fn clean(from: &Path) {
    let _ = std::fs::remove_dir_all(from);
    if let Some(all) = from.parent() {
        let _ = std::fs::remove_dir(all);
    }
}

/// Another program may look at a file just now (Windows then says no): try
/// for a moment.
pub(crate) fn rename_patiently(from: &Path, to: &Path) -> std::io::Result<()> {
    for _ in 0..15 {
        if std::fs::rename(from, to).is_ok() {
            return Ok(());
        }
        if !cfg!(windows) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    std::fs::rename(from, to)
}

/// Out of the way, but not lost.
/// Tells where it is now.
pub(crate) fn put_aside(dir: &Path, old: &Path) -> Result<PathBuf, String> {
    let fail = |e: std::io::Error| format!("{} can't be put aside ({e})", dir.display());
    std::fs::create_dir_all(old).map_err(fail)?;
    let name = dir.file_name().unwrap_or_default().to_string_lossy();
    let when = chrono::Local::now().format("%Y-%m-%d_%H-%M-%S");
    let mut to = old.join(format!("{name}_{when}"));
    let mut n = 2;
    while to.exists() {
        to = old.join(format!("{name}_{when}_{n}"));
        n += 1;
    }
    rename_patiently(dir, &to).map_err(fail)?;
    Ok(to)
}

/// Who the zone in this folder is.
pub fn identity(dir: &Path) -> Option<Fingerprint> {
    std::fs::read(dir.join("server.cert"))
        .ok()
        .map(|c| net::cert::fingerprint_of(&c))
}

/// On the server: it lives at home from now on.
pub fn went_home(dir: &Path) -> Result<(), String> {
    write_whole(&dir.join(GONE), b"Its owner has it at home again.\n")
}

/// At home: the zone lives on a server.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Away {
    /// Where; empty: not told yet.
    pub address: String,
    pub system: String,
    /// It ran at home since, too: there are two sets of records.
    pub here: bool,
    /// All of it arrived at home, but the server didn't say it let go.
    pub arrived: bool,
}

impl Away {
    pub fn open(dir: &Path) -> Option<Away> {
        let text = std::fs::read_to_string(dir.join(AWAY)).ok()?;
        let mut a = Away::default();
        for (k, v) in text.lines().filter_map(|l| l.split_once('=')) {
            match k.trim() {
                "address" => a.address = plain(v, net::directory::MAX_ADDRESS),
                "system" => a.system = plain(v, 20),
                "here" => a.here = v.trim() == "yes",
                "arrived" => a.arrived = v.trim() == "yes",
                _ => {}
            }
        }
        Some(a)
    }

    pub fn save(&self, dir: &Path) -> Result<(), String> {
        let yes = |b| if b { "yes" } else { "no" };
        let text = format!(
            "; This runs on a server (Subspace Eternal).\naddress = {}\nsystem = {}\nhere = \
             {}\narrived = {}\n",
            self.address,
            self.system,
            yes(self.here),
            yes(self.arrived)
        );
        write_whole(&dir.join(AWAY), text.as_bytes())
    }

    /// It is at home again.
    pub fn clear(dir: &Path) -> Result<(), String> {
        match std::fs::remove_file(dir.join(AWAY)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                Err(format!("{AWAY} can't be removed ({e})"))
            }
            _ => Ok(()),
        }
    }
}

/// Show a folder in the computer's own file window.
pub fn show_folder(dir: &Path) {
    let program = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    if let Err(e) = std::process::Command::new(program).arg(dir).spawn() {
        event(format_args!("ERROR {program} can't show the folder: {e}"));
    }
}
