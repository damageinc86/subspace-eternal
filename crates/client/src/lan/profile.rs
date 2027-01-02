//! The player's names and what LAN play remembers between runs: `lan/player.txt` next to the game.

use std::path::Path;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Profile {
    /// The player's name online, where he has no pilot; empty until he has typed one.
    pub name: String,
    /// The one in LAN games. The first name he types is both; then each goes its own
    /// way (owner, 2027-01-01).
    pub lan: String,
    /// Last time's name, when the folder was copied to another computer (or
    /// moved): offered, not taken.
    pub suggested: String,
    /// The Windows firewall was explained once. Windows remembers its answer
    /// per computer and program folder, so a copied game explains it anew.
    pub firewall_told: bool,
}

/// This computer and program folder.
fn place() -> String {
    let computer = std::env::var("COMPUTERNAME").unwrap_or_default();
    let program = std::env::current_exe().unwrap_or_default();
    format!("{computer} {}", program.display())
}

/// Whether `place` is on this computer.
fn same_computer(place: &str) -> bool {
    let computer = std::env::var("COMPUTERNAME").unwrap_or_default();
    !computer.is_empty() && place.starts_with(&format!("{computer} "))
}

const FILE: &str = "player.txt";

impl Profile {
    pub fn load(dir: &Path) -> Profile {
        let text = net::veil::read_text(&dir.join(FILE), Default::default()).unwrap_or_default();
        let value = |key: &str| {
            text.lines()
                .filter_map(|l| l.split_once('='))
                .find(|(k, _)| k.trim().eq_ignore_ascii_case(key))
                .map(|(_, v)| v.trim().to_owned())
        };
        let name = server::name::clean(&value("name").unwrap_or_default());
        // (Before, there was one name.)
        let lan = server::name::clean(&value("lan name").unwrap_or_default());
        let lan = if lan.is_empty() { name.clone() } else { lan };
        let was = value("place").unwrap_or_default();
        if was != place().trim() {
            // A new version in another folder: the same player, but Windows
            // asks about its network again.
            let same = same_computer(&was);
            return Profile {
                name: if same { name.clone() } else { String::new() },
                lan: if same { lan } else { String::new() },
                suggested: name,
                firewall_told: false,
            };
        }
        Profile {
            suggested: name.clone(),
            lan,
            name,
            firewall_told: value("firewall told").as_deref() == Some("yes"),
        }
    }

    /// The first name: for both.
    pub fn begin(&mut self, name: &str) {
        for n in [&mut self.name, &mut self.lan] {
            if n.is_empty() {
                name.clone_into(n);
            }
        }
    }

    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let t = format!(
            "; LAN play (Subspace Eternal)\nname = {}\nlan name = {}\nplace = {}\nfirewall told = {}\n",
            self.name,
            self.lan,
            place().trim(),
            if self.firewall_told { "yes" } else { "no" }
        );
        net::veil::write(&dir.join(FILE), Default::default(), t.as_bytes())
            .map_err(std::io::Error::other)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remembered_and_cleaned() {
        let d = std::env::temp_dir().join(format!("sse-profile-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        assert_eq!(Profile::load(&d), Profile::default());
        let p = Profile {
            name: "Big Dave".into(),
            lan: "Couch Dave".into(),
            suggested: "Big Dave".into(),
            firewall_told: true,
        };
        p.save(&d).unwrap();
        assert_eq!(Profile::load(&d), p);
        // The folder copied to another computer.
        std::fs::write(
            d.join(FILE),
            "name = a:b=c\u{7}\nplace = ELSEWHERE C:\\game.exe\nfirewall told = yes",
        )
        .unwrap();
        let p = Profile::load(&d);
        assert_eq!((p.name.as_str(), p.suggested.as_str()), ("", "ab=c"));
        assert!(!p.firewall_told && p.lan.is_empty());
        // Of a build with one name for both.
        let t = format!("name = Dave\nplace = {}", place());
        std::fs::write(d.join(FILE), t).unwrap();
        let p = Profile::load(&d);
        assert_eq!((&p.name[..], &p.lan[..]), ("Dave", "Dave"));
        let _ = std::fs::remove_dir_all(&d);
    }
}
