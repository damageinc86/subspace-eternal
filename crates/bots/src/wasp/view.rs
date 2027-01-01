//! What a Killer Wasp match tells its bots each tick (read-only). Positions in
//! tiles.

use crate::zero::math::Vector2f;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Upgrade {
    Laser,
    Mace,
    Sword,
    Speed,
    Shield,
}

impl Upgrade {
    pub fn is_weapon(self) -> bool {
        !matches!(self, Upgrade::Speed | Upgrade::Shield)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Role {
    #[default]
    Worker,
    Queen,
    Warrior(Upgrade),
}

/// What stays the same for as long as the arena runs.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ground {
    /// Each team's cargo bays: a point in the middle of each.
    pub bays: [Vec<Vector2f>; 2],
    /// Where the stations are, and what their two sides give.
    pub stations: Vec<(Vector2f, [Upgrade; 2])>,
    /// Tiles where ships crawl.
    pub molasses: Vec<(i64, i64)>,
    /// Everything the mode needs lies between these tiles.
    pub from: (i64, i64),
    pub to: (i64, i64),
}

/// A freighter's dock: where a docked ship is, and who.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Dock {
    pub at: Vector2f,
    pub who: Option<u16>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Inside {
    pub player: u16,
    /// The side that counts now.
    pub pick: u8,
    pub locked: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct View {
    pub ground: Arc<Ground>,
    /// How long the round has run; `None`: there is none.
    pub playing: Option<u32>,
    pub lives: [u32; 2],
    pub filled: [Vec<bool>; 2],
    /// The freighter's way from freq 0's finish line (0) to freq 1's (1).
    pub along: f32,
    pub docks: [Dock; 2],
    pub stations: Vec<(Option<u16>, Option<Inside>)>,
    /// Pods that lie there to be taken.
    pub pods: Vec<Vector2f>,
    /// By player: he carries one; what he is; he has the speed upgrade.
    pub carries: Vec<bool>,
    pub roles: Vec<Role>,
    pub speed: Vec<bool>,
}

impl View {
    pub fn role(&self, id: u16) -> Role {
        self.roles.get(id as usize).copied().unwrap_or_default()
    }
    pub fn carrying(&self, id: u16) -> bool {
        self.carries.get(id as usize).copied().unwrap_or(false)
    }
    /// How far team `f` has brought the freighter: 0.5 at first, 1 is a win.
    pub fn way(&self, f: u16) -> f32 {
        if f == 1 {
            self.along
        } else {
            1.0 - self.along
        }
    }
    /// How much of its bays team `f` has filled, from 0 to 1.
    pub fn stock(&self, f: u16) -> f32 {
        let b = &self.filled[f as usize];
        b.iter().filter(|x| **x).count() as f32 / b.len().max(1) as f32
    }
    /// Team `f`'s stations.
    pub fn owned(&self, f: u16) -> impl Iterator<Item = usize> + '_ {
        (0..self.stations.len()).filter(move |&i| self.stations[i].0 == Some(f))
    }
    /// The nearest of team `f`'s stations to `at` that has upgrade `u`, and on which side.
    pub fn station_with(&self, f: u16, u: Upgrade, at: Vector2f) -> Option<(usize, u8)> {
        self.owned(f)
            .filter_map(|i| {
                let (p, sides) = self.ground.stations[i];
                let side = sides.iter().position(|&s| s == u)?;
                Some((p.distance(at), i, side as u8))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, i, s)| (i, s))
    }
}
