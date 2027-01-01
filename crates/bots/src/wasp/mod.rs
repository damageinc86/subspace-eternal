//! The bots of Killer Wasp (owner, 2026-12-30): a captain for each team gives
//! out the jobs, a pilot in each ship does his. Design: section 20 of
//! `docs/superpowers/specs/2026-12-29-killer-wasp-design.md`.

mod field;
mod pilot;
mod team;
pub mod view;

pub use pilot::Pilot;
pub use team::{Captain, Job, Plan};
pub use view::View;

use crate::brain::MapCache;
use crate::skill::Skill;
use crate::zero::math::{v2, Vector2f};
use sim::player::Player;
use sim::ship::Input;
use sim::world::World;
use sim::UNITS_PER_TILE;
use std::collections::BTreeMap;

/// Where a player is, and how he moves (tiles, tiles a second).
pub(crate) fn at(p: &Player) -> Vector2f {
    let k = UNITS_PER_TILE as f32;
    v2(p.ship.x as f32 / k, p.ship.y as f32 / k)
}
pub(crate) fn speed_of(p: &Player) -> Vector2f {
    let k = 100.0 / UNITS_PER_TILE as f32;
    v2(p.ship.vx as f32 * k, p.ship.vy as f32 * k)
}
pub(crate) fn flying(p: &Player) -> bool {
    p.in_game && !p.left && !p.spectating && !p.is_dead()
}

/// The bots of an arena where Killer Wasp runs.
pub struct Live {
    pub view: View,
    pub captains: [Captain; 2],
    pilots: BTreeMap<u16, Pilot>,
    seed: i32,
}

impl Live {
    pub fn new(seed: i32) -> Live {
        Live {
            view: View::default(),
            captains: [Captain::new(0, seed ^ 0x55), Captain::new(1, seed)],
            pilots: BTreeMap::new(),
            seed,
        }
    }

    pub fn forget(&mut self, id: u16) {
        self.pilots.remove(&id);
    }

    pub fn pilot(&self, id: u16) -> Option<&Pilot> {
        self.pilots.get(&id)
    }

    /// Once a tick, before the pilots: the captains look at the match.
    /// Returns lines for the session log.
    pub fn refresh(&mut self, world: &World, bots: &[u16]) -> Vec<String> {
        let mut log = Vec::new();
        for c in &mut self.captains {
            c.think(world, &self.view, bots, &mut log);
        }
        log
    }

    /// Bot `id`'s keys.
    pub fn keys(&mut self, world: &World, id: u16, skill: Skill, cache: &mut MapCache) -> Input {
        let seed = self.seed ^ (i32::from(id) << 12) ^ 0x1234;
        let pilot = self.pilots.entry(id).or_insert_with(|| Pilot::new(seed));
        let f = world.players[id as usize].frequency;
        let Some(captain) = self.captains.get(f as usize) else {
            return Input::NONE;
        };
        pilot.think(world, &self.view, captain, id, skill, cache)
    }
}
