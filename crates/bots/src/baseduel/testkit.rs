//! Small worlds for the Base Duel bot tests: a walled middle (spawn area
//! round 512,512) and a walled L-shaped base apart from it (tile 0 at
//! 106,111, tile 1 at 148,148), so "in the middle" and "in the base"
//! aren't connected, as on a real Base Duel map.

use crate::brain::MapCache;
use crate::duelview::DuelView;
use crate::zero::behavior::{Blackboard, BotController, ExecuteContext};
use sim::map::TileMap;
use sim::rng::VieRng;
use sim::settings::{ShipKind, SpawnArea};
use sim::world::World;
use sim::UNITS_PER_TILE;

pub const WALL: u8 = 1;
pub const TILES: [(i64, i64); 2] = [(106, 111), (148, 148)];
pub const BASE: u32 = 3;

/// The map: middle box 500..=524 (open inside 502..=522), the L base.
pub fn map() -> TileMap {
    let mut m = TileMap::empty();
    for x in 100..=160 {
        for y in 100..=160 {
            let across = (110..=113).contains(&y) && (105..=150).contains(&x);
            let down = (147..=150).contains(&x) && (110..=150).contains(&y);
            if !(across || down) {
                m.set(x, y, WALL);
            }
        }
    }
    for x in 498..=526 {
        for y in 498..=526 {
            if !((502..=522).contains(&x) && (502..=522).contains(&y)) {
                m.set(x, y, WALL);
            }
        }
    }
    m
}

/// A world on [`map`] with players `(ship, freq, tile)`, in the game.
pub fn world(players: &[(ShipKind, u16, (i64, i64))]) -> World {
    let mut w = World::new(map());
    w.arena.spawns = [SpawnArea {
        x: 512,
        y: 512,
        radius: 5,
    }; 4];
    for &(ship, freq, _) in players {
        w.add_player(ship, freq);
    }
    w.step(&vec![sim::ship::Input::NONE; players.len()]);
    for (i, &(_, _, t)) in players.iter().enumerate() {
        place(&mut w, i, t);
    }
    w
}

/// Put player `i` on tile `t`, still.
pub fn place(w: &mut World, i: usize, (x, y): (i64, i64)) {
    let s = &mut w.players[i].ship;
    s.x = x * UNITS_PER_TILE + UNITS_PER_TILE / 2;
    s.y = y * UNITS_PER_TILE + UNITS_PER_TILE / 2;
    s.vx = 0;
    s.vy = 0;
}

/// The match playing base [`BASE`].
pub fn playing() -> Option<DuelView> {
    Some(DuelView {
        base: Some(BASE),
        tiles: Some(TILES),
        playing: true,
    })
}

/// One bot's state kept between ticks in a test.
#[derive(Default)]
pub struct Bot {
    pub bb: Blackboard,
    pub bot: BotController,
    pub cache: MapCache,
    pub state: super::Shared,
}

impl Bot {
    pub fn new(role: i32) -> Self {
        let mut b = Self::default();
        b.bb.set(super::ROLE_KEY, role);
        b
    }

    /// Run `f` with player `me`'s context on `w`.
    pub fn with<T>(
        &mut self,
        w: &World,
        me: u16,
        duel: Option<DuelView>,
        f: impl FnOnce(&mut ExecuteContext) -> T,
    ) -> T {
        let mut rng = VieRng::new(1);
        let mut ctx = ExecuteContext {
            bb: &mut self.bb,
            world: w,
            me,
            bot: &mut self.bot,
            cache: &mut self.cache,
            tw: None,
            duel,
            rng: &mut rng,
            dt: 0.01,
        };
        f(&mut ctx)
    }

    /// Run `f` with player `me`'s context (the match playing [`BASE`])
    /// and the bot's shared state.
    pub fn run<T>(
        &mut self,
        w: &World,
        me: u16,
        f: impl FnOnce(&mut ExecuteContext, super::Shared) -> T,
    ) -> T {
        let s = self.state.clone();
        self.with(w, me, playing(), |ctx| f(ctx, s))
    }
}
