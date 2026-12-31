//! Settings sets on disk: `conf\<name>\<name>.conf` next to the game.
//! A folder can also hold additional settings files for the arena builder.

use super::conf_doc::ConfDoc;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

/// The `conf` folder next to the game.
pub fn conf_dir() -> PathBuf {
    crate::bot_files::program_dir().join("conf")
}

/// A folder in `conf`.
#[derive(Clone, Debug, PartialEq)]
pub struct SetEntry {
    pub name: String,
    /// `<name>\<name>.conf`, else the folder's first `.conf` by name.
    pub file: Option<PathBuf>,
    /// Why the folder can't be opened (no `.conf` in it).
    pub problem: Option<String>,
}

/// The sets in `dir`, folders sorted by name (case ignored). A missing
/// `dir` has none.
pub fn list(dir: &Path) -> Vec<SetEntry> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<SetEntry> = rd
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let file = conf_in(&e.path(), &name);
            let problem = file
                .is_none()
                .then(|| "No .conf file in this folder.".to_owned());
            SetEntry {
                name,
                file,
                problem,
            }
        })
        .collect();
    out.sort_by_key(|e| e.name.to_lowercase());
    out
}

/// `folder\<name>.conf`, else the folder's first `.conf` by name.
fn conf_in(folder: &Path, name: &str) -> Option<PathBuf> {
    let own = folder.join(format!("{name}.conf"));
    if own.is_file() {
        return Some(own);
    }
    let mut confs: Vec<PathBuf> = std::fs::read_dir(folder)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .is_some_and(|x| x.eq_ignore_ascii_case("conf"))
        })
        .collect();
    confs.sort();
    confs.into_iter().next()
}

/// Starting points for a new set: the game's own settings.
pub fn templates() -> [(&'static str, &'static str); 4] {
    [
        (
            "SVS (built in)",
            include_str!("../../../../assets/ships/svs.conf"),
        ),
        (
            "Trench Wars (built in)",
            include_str!("../../../../assets/ships/trench.conf"),
        ),
        (
            "Killer Wasp (built in)",
            include_str!("../../../../assets/ships/killer-wasp.conf"),
        ),
        (
            "Team versus (built in)",
            include_str!("../../../../assets/ships/versus.conf"),
        ),
    ]
}

/// `name` without the ` (Dave)` a LAN download puts behind what the player
/// has already: such things can be saved again under their name.
pub fn without_host(name: &str) -> &str {
    let ok = |c: char| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_');
    let mut left = name;
    while let Some((start, end)) = left.strip_suffix(')').and_then(|n| n.rsplit_once(" (")) {
        if end.is_empty() || !end.chars().all(ok) {
            break;
        }
        left = start;
    }
    left
}

/// Whether `name` can be a set's folder and file name, with the reason
/// shown to the user if not.
pub fn valid_name(name: &str) -> Result<(), String> {
    let name = without_host(name);
    let ok = |c: char| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_');
    if name.trim().is_empty() {
        Err("Type a name for the set.".into())
    } else if name.chars().count() > 40 {
        Err("Use 40 letters or fewer.".into())
    } else if !name.chars().all(ok) || name.trim() != name {
        Err("Use only letters, digits, spaces, - and _ (no spaces at the ends).".into())
    } else {
        Ok(())
    }
}

/// A new set `name` in `dir` holding `text`; its file's path.
pub fn create(dir: &Path, name: &str, text: &str) -> Result<PathBuf, String> {
    valid_name(name)?;
    // Windows file names ignore case, accented letters included.
    let low = name.to_lowercase();
    let taken = list(dir).iter().any(|e| e.name.to_lowercase() == low);
    if taken {
        return Err("A set with that name already exists.".into());
    }
    let folder = dir.join(name);
    let file = folder.join(format!("{name}.conf"));
    std::fs::create_dir_all(&folder)
        .and_then(|()| std::fs::write(&file, text))
        .map_err(|e| format!("Couldn't create {}: {e}", file.display()))?;
    Ok(file)
}

/// Create a settings file in an existing folder without replacing a file.
pub fn create_file(dir: &Path, name: &str, text: &str) -> Result<PathBuf, String> {
    valid_name(name)?;
    let filename = format!("{name}.conf");
    let low = filename.to_lowercase();
    let path = dir.join(&filename);
    let collision = "A settings file with that name already exists in this folder.";
    let create_error = |e: std::io::Error| format!("Couldn't create {}: {e}", path.display());
    for entry in std::fs::read_dir(dir).map_err(create_error)? {
        if entry
            .map_err(create_error)?
            .file_name()
            .to_string_lossy()
            .to_lowercase()
            == low
        {
            return Err(collision.into());
        }
    }
    let mut file = std::fs::File::create_new(&path).map_err(|e| match e.kind() {
        ErrorKind::AlreadyExists => collision.into(),
        _ => create_error(e),
    })?;
    if let Err(e) = file.write_all(text.as_bytes()) {
        drop(file);
        let _ = std::fs::remove_file(&path);
        return Err(create_error(e));
    }
    Ok(path)
}

/// A set's file (text read as UTF-8, odd bytes replaced).
pub fn read(file: &Path) -> Result<ConfDoc, String> {
    std::fs::read(file)
        .map(|b| ConfDoc::parse(&String::from_utf8_lossy(&b)))
        .map_err(|e| format!("Couldn't read {}: {e}", file.display()))
}

/// Write `doc` to `file`.
pub fn save(file: &Path, doc: &ConfDoc) -> Result<(), String> {
    std::fs::write(file, doc.text()).map_err(|e| format!("Couldn't save {}: {e}", file.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fresh, empty folder for one test.
    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ssr-sets-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn what_came_from_a_host_can_be_saved_again() {
        for good in ["pub (Dave)", "pub (Dave 2)", "pub (Dave) (Ann-B)"] {
            assert_eq!(valid_name(good), Ok(()), "{good}");
        }
        for bad in [
            "(Dave)",
            "pub (",
            "pub ()",
            "pub (a/b)",
            "pub(Dave)",
            "a.b (Dave)",
        ] {
            assert!(valid_name(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn names_differing_only_in_case_are_taken() {
        let d = scratch("case");
        create(&d, "ärger", "[Flag]\n").unwrap();
        assert!(create(&d, "Ärger", "[Warbird]\n").is_err());
        assert!(create(&d, "ÄRGER", "[Warbird]\n").is_err());
    }

    #[test]
    fn list_missing_dir_is_empty() {
        let d = scratch("missing").join("nope");
        assert!(list(&d).is_empty());
    }

    #[test]
    fn list_finds_sets_and_problems() {
        let d = scratch("list");
        for (folder, file) in [
            ("b", Some("b.conf")),
            ("A", Some("other.conf")),
            ("empty", None),
        ] {
            std::fs::create_dir_all(d.join(folder)).unwrap();
            if let Some(f) = file {
                std::fs::write(d.join(folder).join(f), "[Warbird]\n").unwrap();
            }
        }
        std::fs::write(d.join("loose.conf"), "").unwrap(); // not a folder: ignored
        let l = list(&d);
        let names: Vec<_> = l.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["A", "b", "empty"]);
        assert!(l[0].file.as_ref().unwrap().ends_with("other.conf"));
        assert!(l[1].file.as_ref().unwrap().ends_with("b.conf"));
        assert!(l[2].file.is_none() && l[2].problem.is_some());
    }

    #[test]
    fn create_then_read_round_trips() {
        let d = scratch("create");
        let svs = templates()[0].1;
        assert!(svs.contains("[Warbird]"));
        let f = create(&d, "My Set", svs).unwrap();
        assert!(f.ends_with(Path::new("My Set").join("My Set.conf")));
        assert_eq!(read(&f).unwrap().text(), svs);
        assert!(create(&d, "My Set", svs).is_err());
        assert!(
            create(&d, "my set", svs).is_err(),
            "names differing in case clash on Windows"
        );
    }

    #[test]
    fn names() {
        for bad in [
            "",
            "  ",
            ".",
            "..",
            "../x",
            "a/b",
            "a\\\\b",
            "a:b",
            &"x".repeat(41),
        ] {
            assert!(valid_name(bad).is_err(), "{bad:?}");
        }
        assert!(valid_name("Trench v2_test-1").is_ok());
    }

    #[test]
    fn save_writes_and_errors_are_reported() {
        let d = scratch("save");
        let f = create(&d, "s", "[A]\nK=1\n").unwrap();
        let mut doc = read(&f).unwrap();
        doc.set("A", "K", "2");
        save(&f, &doc).unwrap();
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "[A]\nK=2\n");
        let gone = d.join("missing").join("x.conf");
        let e = save(&gone, &doc).unwrap_err();
        assert!(e.contains("x.conf"), "{e}");
        assert!(read(&gone).is_err());
    }
}
