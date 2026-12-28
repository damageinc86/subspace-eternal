//! `%tickname`, `%squad` and the like in messages and macros: the value is
//! put in as the line is sent (owner, 2026-12-27: as Continuum; the list is
//! that of its F1 help).

use crate::game::Game;

/// Whom we killed last and who us, by name (he may be gone by now).
#[derive(Default)]
pub struct Last {
    killer: String,
    killed: String,
}

impl Last {
    /// Every frame, after the ticks.
    pub fn follow(&mut self, game: &Game) {
        for e in &game.events {
            if let sim::world::Event::Killed { player, killer } = e {
                if player == killer {
                    continue;
                }
                if *player == game.me {
                    self.killer = game.player_name(*killer);
                } else if *killer == game.me {
                    self.killed = game.player_name(*player);
                }
            }
        }
    }
}

/// Continuum's names for the parts of a map, five by five. (Its strings
/// 0x4ab430 to 0x4ab550. That the parts are of one size is our reading.)
const AREAS: [[&str; 5]; 5] = [
    [
        "UpperLeft Corner",
        "FarUp-Left",
        "FarUp",
        "FarUp-Right",
        "UpperRight Corner",
    ],
    ["Up-FarLeft", "Up-Left", "Up", "Up-Right", "Up-FarRight"],
    ["FarLeft", "Left", "Center", "Right", "FarRight"],
    [
        "Down-FarLeft",
        "Down-Left",
        "Down",
        "Down-Right",
        "Down-FarRight",
    ],
    [
        "LowerLeft Corner",
        "FarDown-Left",
        "FarDown",
        "FarDown-Right",
        "LowerRight Corner",
    ],
];

fn area(x: i64, y: i64) -> &'static str {
    let part = |p: i64| (p.clamp(0, 16383) * 5 / 16384) as usize;
    AREAS[part(y)][part(x)]
}

pub type Words = Vec<(&'static str, String)>;

/// What each stands for now. (In this order: "redname" before "red".)
pub fn words(game: &Game, last: &Last, ticked: Option<u16>) -> Words {
    let me = game.player();
    let (x, y) = (me.ship.x / 1000, me.ship.y / 1000);
    // The nearest enemy with flags, of those our radar shows.
    let red = crate::combat::ship_marks(game)
        .into_iter()
        .filter(|m| !m.2 && game.world.players[m.0 as usize].ship.flags > 0)
        .min_by_key(|m| (m.1 .0 - x).pow(2) + (m.1 .1 - y).pow(2))
        .map(|m| {
            let s = &game.world.players[m.0 as usize].ship;
            (game.player_name(m.0), s.bounty, s.flags)
        });
    let squad = game.squads.iter().find(|s| s.0 == game.me);
    let of = |f: &dyn Fn(&(String, u16, u16)) -> String| red.as_ref().map_or(String::new(), f);
    vec![
        (
            "tickname",
            ticked.map_or(String::new(), |t| game.player_name(t)),
        ),
        (
            "selfname",
            game.my_name.clone().unwrap_or_else(|| "You".into()),
        ),
        ("squad", squad.map_or(String::new(), |s| s.1.clone())),
        ("freq", me.frequency.to_string()),
        ("bounty", me.ship.bounty.to_string()),
        ("flags", me.ship.flags.to_string()),
        ("energy", (me.ship.energy / 1000).to_string()),
        ("killer", last.killer.clone()),
        ("killed", last.killed.clone()),
        ("coord", crate::radar::map_square(x, y)),
        ("area", area(x, y).into()),
        ("redname", of(&|r| r.0.clone())),
        ("redbounty", of(&|r| r.1.to_string())),
        ("redflags", of(&|r| r.2.to_string())),
        ("red", of(&|r| format!("{}({}:{})", r.0, r.1, r.2))),
    ]
}

/// The line with everything put in. Passwords stay as they are typed.
pub fn fill(line: &str, words: &Words) -> String {
    let command = crate::commands::word(line);
    let secret = command.starts_with("?squad") || crate::lan::pilots::is_command(line);
    if secret || !line.contains('%') {
        return line.to_owned();
    }
    let mut out = String::new();
    let mut rest = line;
    while let Some(i) = rest.find('%') {
        out += &rest[..i];
        rest = &rest[i + 1..];
        let is = |w: &&(&str, String)| {
            (rest.get(..w.0.len())).is_some_and(|r| r.eq_ignore_ascii_case(w.0))
        };
        match words.iter().find(is) {
            Some(w) => {
                out += &w.1;
                rest = &rest[w.0.len()..];
            }
            None => out.push('%'),
        }
    }
    out + rest
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_are_put_in() {
        let mut g = Game::new(sim::map::TileMap::empty());
        g.my_name = Some("Dave".into());
        g.squads.push((g.me, "The Aces".into()));
        let ann = g.world.add_remote(sim::settings::ShipKind::Warbird, 77);
        let far = g.world.add_remote(sim::settings::ShipKind::Warbird, 77);
        g.names.push((ann, "Ann".into()));
        g.names.push((far, "Far".into()));
        let me = g.me as usize;
        for (i, x) in [(me, 100), (ann as usize, 300), (far as usize, 9000)] {
            let p = &mut g.world.players[i];
            (p.ship.x, p.ship.y) = (x * 1000, 15_000_000);
            p.in_game = true;
        }
        let s = &mut g.world.players[ann as usize].ship;
        (s.flags, s.bounty) = (3, 40);
        g.world.players[far as usize].ship.flags = 9;
        g.events = vec![sim::world::Event::Killed {
            player: g.me,
            killer: ann,
        }];
        let mut last = Last::default();
        last.follow(&g);
        let w = words(&g, &last, Some(far));
        let f = |t: &str| fill(t, &w);
        assert_eq!(
            f("//%selfname of %squad at %coord (%area), after %killer%"),
            "//Dave of The Aces at A19 (LowerLeft Corner), after Ann%"
        );
        assert_eq!(
            f("%red %redname %RedFlags %redbounty"),
            "Ann(40:3) Ann 3 40"
        );
        assert_eq!(
            f(":%tickname:hi 100% sure %nothing"),
            ":Far:hi 100% sure %nothing"
        );
        assert_eq!(f("[%killed]"), "[]");
        // A password isn't touched.
        let t = "?squadcreate=a:%red%freq";
        assert_eq!(f(t), t);
        // Whoever hides isn't given away.
        g.world.players[ann as usize].ship.status |= sim::ship::flags::STEALTH;
        assert_eq!(fill("%redname", &words(&g, &last, None)), "Far");
    }

    #[test]
    fn parts_of_the_map() {
        assert_eq!(area(0, 0), "UpperLeft Corner");
        assert_eq!(area(8192, 8192), "Center");
        assert_eq!(area(16383, 16383), "LowerRight Corner");
        assert_eq!(area(8192, 4000), "Up");
    }
}
