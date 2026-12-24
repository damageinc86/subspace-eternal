//! What LAN play remembers between runs: `lan/player.txt` next to the game.

use std::path::Path;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Profile {
    /// The player's name; empty until he has typed one.
    pub name: String,
    /// The Windows firewall was explained once.
    pub firewall_told: bool,
}

const FILE: &str = "player.txt";

impl Profile {
    pub fn load(dir: &Path) -> Profile {
        let text = std::fs::read_to_string(dir.join(FILE)).unwrap_or_default();
        let value = |key: &str| {
            text.lines()
                .filter_map(|l| l.split_once('='))
                .find(|(k, _)| k.trim().eq_ignore_ascii_case(key))
                .map(|(_, v)| v.trim().to_owned())
        };
        Profile {
            name: server::name::clean(&value("name").unwrap_or_default()),
            firewall_told: value("firewall told").as_deref() == Some("yes"),
        }
    }

    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        std::fs::write(
            dir.join(FILE),
            format!(
                "; LAN play (Subspace Eternal)\nname = {}\nfirewall told = {}\n",
                self.name,
                if self.firewall_told { "yes" } else { "no" }
            ),
        )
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
            firewall_told: true,
        };
        p.save(&d).unwrap();
        assert_eq!(Profile::load(&d), p);
        std::fs::write(d.join(FILE), "name = a:b=c\u{7}").unwrap();
        assert_eq!(Profile::load(&d).name, "ab=c");
        let _ = std::fs::remove_dir_all(&d);
    }
}
