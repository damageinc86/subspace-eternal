//! Developer option `SSR_SCRIPT=<file>`: do what the file says at the ticks
//! it says, in the arena started by the other developer options (tests with
//! pictures; players never need it). One line each:
//!
//! ```text
//! 100 say .startkw          what we type to the game mode
//! 200 at 512 500 10         put our ship on a tile, facing 10 of 40
//! 210 hold up fire          the keys held from now on (none: let go)
//! 240 spectate              leave play, or come back
//! 250 shot /tmp/a.png       save the picture
//! 260 stats 1              open the stats window on its second tab ('1 3': on that page of it;
//!                            '1 0 1 Ann': all about her of team 1)
//! 270 arena 1              go to that arena of the zone
//! 300 quit
//! ```

use crate::game::Game;
use sim::ship::Input;

#[derive(Default)]
pub struct Script {
    /// Lines still to do, the next one last.
    lines: Vec<(u64, String)>,
    held: Input,
}

/// What the main loop must do itself, after drawing.
#[derive(Debug, Default, PartialEq)]
pub struct Asked {
    pub shot: Option<String>,
    pub quit: bool,
    pub say: Vec<String>,
    pub arena: Option<usize>,
    /// Open the stats window on this tab, and page; all about whom.
    pub stats: Option<(usize, usize, Option<String>)>,
}

impl Script {
    pub fn load() -> Option<Script> {
        let file = std::env::var("SSR_SCRIPT").ok()?;
        Some(Script::parse(&std::fs::read_to_string(file).ok()?))
    }

    fn parse(text: &str) -> Script {
        let mut lines: Vec<(u64, String)> = text
            .lines()
            .filter_map(|l| {
                let (at, rest) = l.trim().split_once(' ')?;
                Some((at.parse().ok()?, rest.trim().to_owned()))
            })
            .collect();
        lines.sort_by_key(|l| l.0);
        lines.reverse();
        Script {
            lines,
            held: Input::NONE,
        }
    }

    /// Do what is due; stops at a picture, which must be drawn first.
    pub fn run(&mut self, game: &mut Game) -> Asked {
        let mut asked = Asked::default();
        while self.lines.last().is_some_and(|l| l.0 <= game.tick) {
            let Some((_, line)) = self.lines.pop() else {
                break;
            };
            let (verb, rest) = line.split_once(' ').unwrap_or((&line, ""));
            match verb {
                "say" => asked.say.push(rest.to_owned()),
                "arena" => asked.arena = rest.parse().ok(),
                "at" => {
                    let n: Vec<i64> = rest.split(' ').filter_map(|n| n.parse().ok()).collect();
                    if let [x, y, d] = n[..] {
                        game.world.warp_to_tile(game.me, x, y, true);
                        let s = &mut game.world.players[game.me as usize].ship;
                        s.rotation = d * 1000;
                    }
                }
                "hold" => {
                    let on = |k: &str| rest.split(' ').any(|w| w == k);
                    self.held = Input {
                        forward: on("up"),
                        backward: on("down"),
                        left: on("left"),
                        right: on("right"),
                        bullet: on("fire"),
                        ..Input::NONE
                    };
                }
                "spectate" => game.toggle_spectate(),
                "shot" => {
                    asked.shot = Some(rest.to_owned());
                    break;
                }
                "stats" => {
                    let mut w = rest.splitn(3, ' ');
                    let mut n = || w.next().and_then(|n| n.parse().ok()).unwrap_or(0);
                    asked.stats = Some((n(), n(), w.next().map(str::to_owned)));
                }
                "quit" => asked.quit = true,
                _ => eprintln!("SSR_SCRIPT: what is \"{line}\"?"),
            }
        }
        asked
    }

    pub fn held(&self) -> Input {
        self.held
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_run_at_their_ticks_and_wait_for_a_picture() {
        let mut g = Game::new(sim::map::TileMap::empty());
        let mut s = Script::parse("5 shot a.png\n3 hold up fire\n\nnonsense\n5 quit\n");
        assert_eq!(s.run(&mut g), Asked::default());
        g.tick = 5;
        assert_eq!(s.run(&mut g).shot.as_deref(), Some("a.png"));
        assert!(s.held().forward && s.held().bullet && !s.held().left);
        assert!(s.run(&mut g).quit);
    }
}
