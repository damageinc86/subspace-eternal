//! The zone a beacon runs, as host and players make their games from it:
//! a built-in zone, or a crate with the files it came with. Always from
//! the host's own bytes, never from what lies in anybody's folders, so all
//! play the same.

use super::files;
use crate::game::Game;
use crate::library::Library;
use crate::zonecrate::{self, ArenaSource, ZoneArena, ZoneCrate};
use modes::versus_hall::Hall;
use server::SharedFile;
use sim::settings::ShipKind;

pub struct Zone {
    /// A built-in zone's key, or the crate's file name (small letters).
    pub key: String,
    /// The crate first. None: built in.
    pub files: Vec<SharedFile>,
    c: ZoneCrate,
    lib: Library,
    /// Team versus arenas with copies: what they share, and which copy each
    /// arena is. (By arena.)
    halls: Vec<Option<(Hall, usize)>>,
}

impl Zone {
    pub fn built_in(key: &str) -> Result<Zone, String> {
        let lib = Library::builtin();
        let text = lib
            .crates
            .get(key)
            .ok_or("This beacon runs a zone your game doesn't have.")?;
        let c = zonecrate::parse(text)?;
        Ok(Zone::with_copies(key.to_owned(), Vec::new(), c, lib))
    }

    /// Team versus arenas get as many copies as matches may be played at
    /// once; they come after all others, whose places stay as they were.
    fn with_copies(key: String, files: Vec<SharedFile>, mut c: ZoneCrate, lib: Library) -> Zone {
        let of = |c: &ZoneCrate| match modes::parse(lib.modes.get(&c.mode)?).ok()?.kind {
            modes::ModeKind::TeamVersus(r) => Some(r.matches),
            _ => None,
        };
        let matches = |a: &ZoneArena| match &a.source {
            ArenaSource::Builtin(k) => of(&zonecrate::parse(lib.crates.get(k)?).ok()?),
            ArenaSource::Pack(b) => {
                let p = crate::arena_builder::pack::read_bytes(b).ok()?;
                match modes::parse(&p.mode).ok()?.kind {
                    modes::ModeKind::TeamVersus(r) => Some(r.matches),
                    _ => None,
                }
            }
        };
        if files.is_empty() && c.arenas.is_empty() && of(&c).is_some_and(|n| n > 1) {
            // (A built-in zone of one arena.)
            c.arenas.push(ZoneArena {
                name: zonecrate::arena_name(&c.name),
                source: ArenaSource::Builtin(key.clone()),
                copy_of: None,
            });
        }
        let own = c.arenas.len();
        let mut halls = vec![None; own];
        for i in 0..own {
            let n = matches(&c.arenas[i]).unwrap_or(1) as usize;
            if n < 2 {
                continue;
            }
            let base = c.arenas[i].clone();
            let mut all = vec![(i, base.name.clone())];
            for k in 2..=n {
                let taken = |n: &str| c.arenas.iter().any(|a| a.name.eq_ignore_ascii_case(n));
                // ("versus2", not "teamversustestzone2".)
                let short = match &base.source {
                    ArenaSource::Builtin(k) => k,
                    _ => &base.name,
                };
                let mut name = format!("{short}{k}");
                while taken(&name) {
                    name.push('b');
                }
                all.push((c.arenas.len(), name.clone()));
                c.arenas.push(ZoneArena {
                    name,
                    source: base.source.clone(),
                    copy_of: Some(i),
                });
            }
            let hall = Hall::new(&all);
            halls.resize(c.arenas.len(), None);
            for (which, (at, _)) in all.iter().enumerate() {
                halls[*at] = Some((hall.clone(), which));
            }
        }
        Zone {
            key,
            files,
            c,
            lib,
            halls,
        }
    }

    /// For each arena the one it is a copy of, or itself.
    pub fn copies(&self) -> Vec<usize> {
        let of = |(i, a): (usize, &ZoneArena)| a.copy_of.unwrap_or(i);
        match self.c.arenas.len() {
            0 => vec![0],
            _ => self.c.arenas.iter().enumerate().map(of).collect(),
        }
    }

    /// From files that passed [`files::check_list`].
    pub fn own(files: Vec<SharedFile>) -> Result<Zone, String> {
        for f in &files {
            files::check_contents(&f.path, &f.data)?;
        }
        let of = files.first().ok_or("the zone's crate is missing")?;
        let key = (of.path.strip_prefix("crates/"))
            .and_then(|n| n.rsplit_once('.'))
            .ok_or("the zone's crate is missing")?
            .0
            .to_lowercase();
        let mut lib = Library::builtin();
        let c = if zonecrate::is_zip(&of.data) {
            zonecrate::read_zone(&of.data)?
        } else {
            for m in lib.add_files(&files) {
                crate::freeze_log::event(format_args!("lan: {m}"));
            }
            zonecrate::parse(&String::from_utf8_lossy(&of.data))?
        };
        if c.arenas.is_empty() && c.map.is_empty() {
            return Err("It has no main arena. Edit its crate to add one.".into());
        }
        Ok(Zone::with_copies(key, files, c, lib))
    }

    pub fn name(&self) -> &str {
        super::BUILT_IN
            .iter()
            .find(|(k, _)| self.files.is_empty() && *k == self.key)
            .map_or(&self.c.name, |(_, n)| n)
    }

    /// The arenas' names, the main one first; at least one.
    pub fn arenas(&self) -> Vec<String> {
        if self.c.arenas.is_empty() {
            return vec![zonecrate::arena_name(&self.c.name)];
        }
        self.c.arenas.iter().map(|a| a.name.clone()).collect()
    }

    /// The zone's hidden number, by which its scores are known; a built-in
    /// zone's is its name.
    pub fn number(&self) -> String {
        let number = (self.files.first()).and_then(|f| zonecrate::number_of(&f.data));
        number.unwrap_or_else(|| self.key.clone())
    }

    /// A short fingerprint of the zone as it is now, noted beside its
    /// matches.
    pub fn version(&self) -> String {
        if self.files.is_empty() {
            return "built in".into();
        }
        let all: Vec<u8> = self.files.iter().flat_map(|f| f.sha).collect();
        let sha = net::cert::sha256(&all);
        sha[..4].iter().map(|b| format!("{b:02x}")).collect()
    }

    /// The arenas' numbers (empty: none) and names.
    pub fn numbered_arenas(&self) -> Vec<(String, String)> {
        let number = |i: usize| match self.c.arenas.get(i) {
            // (A copy is known by its name.)
            Some(ZoneArena {
                source: ArenaSource::Pack(b),
                copy_of: None,
                ..
            }) => crate::arena_builder::pack::read_bytes(b).map_or(String::new(), |p| p.number),
            _ => String::new(),
        };
        (self.arenas().into_iter().enumerate())
            .map(|(i, name)| (number(i), name))
            .collect()
    }

    /// What the zone's game modes may need besides its own arenas.
    pub fn library(&self) -> &Library {
        &self.lib
    }

    fn game(&self, i: usize, kind: ShipKind, bots: bool) -> Result<Game, String> {
        let mut c = self.c.clone();
        if !bots {
            // They fly on the host's computer.
            c.bots.clear();
            c.lineup = None;
        }
        let mut g = if c.arenas.is_empty() {
            Game::from_crate(&self.key, &c, &self.lib, kind, None)?
        } else {
            Game::from_zone_arena(&self.key, &c, i, &self.lib, kind)?
        };
        // Where teams start is saved with the bots, and concerns everybody.
        let spawns = self.c.lineup.as_deref();
        if let Some(s) = spawns.and_then(crate::bot_files::parse_spawns) {
            g.set_spawns(s);
        }
        if !bots {
            g.bots.lineup = Default::default();
        }
        Ok(g)
    }

    /// Arena `i` as the beacon runs it, with the crate's bots.
    pub fn host(&self, i: usize) -> Result<Game, String> {
        self.host_with(i, None)
    }

    /// The same with the line-up `bots` (as in a zone's bot file) in place
    /// of the crate's, whose bot sets may be on its maker's computer only.
    pub fn host_with(&self, i: usize, bots: Option<&str>) -> Result<Game, String> {
        let mut g = self.game(i, ShipKind::Warbird, bots.is_none())?;
        if let Some(text) = bots {
            g.bots.lineup = crate::bot_files::parse_zone(text).0;
        }
        let name = match self.c.arenas.get(i) {
            Some(a) => a.name.clone(),
            None => self.key.clone(),
        };
        if let (Some(v), Some(Some((hall, which)))) = (g.mode.versus_mut(), self.halls.get(i)) {
            v.share(hall.clone(), *which);
        }
        g.run_beacon(&name);
        g.bots.prepare(&g.world);
        Ok(g)
    }

    /// Arena `i` for a player: his ship on team `freq`.
    pub fn member(&self, i: usize, kind: ShipKind, freq: u16, name: &str) -> Result<Game, String> {
        let mut g = self.game(i, kind, false)?;
        g.join_beacon(freq, name);
        Ok(g)
    }
}

#[cfg(test)]
mod freeze {
    use super::*;
    /// cargo test --release -p zones first_bots -- --ignored --nocapture
    #[test]
    #[ignore = "a measurement"]
    fn first_bots() {
        for key in ["svs", "trench", "king", "killer-wasp"] {
            for set in bots::set::builtin_sets() {
                let g = Zone::built_in(key).unwrap().host(0).unwrap();
                let mut host = crate::lan::host::Host::new(g, "1");
                let g = &mut host.game;
                g.bots.lineup = Default::default();
                g.bots.lineup.add_set(&set);
                g.bots.lineup.deploy_all = true;
                let mut worst = vec![];
                for t in 1..3000 {
                    let b = std::time::Instant::now();
                    server::arena::Arena::tick(&mut host, t);
                    let ms = b.elapsed().as_millis();
                    if ms >= 8 {
                        worst.push((t, ms));
                    }
                }
                println!("{key} {}: {:?}", set.name, &worst[..worst.len().min(12)]);
            }
        }
    }
}
