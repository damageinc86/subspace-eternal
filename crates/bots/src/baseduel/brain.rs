//! A Base Duel bot's brain: its tree, blackboard and controls. Built like
//! a zero bot's (zero's blackboard, steering, movement and energy guesses,
//! used as they are), but a brain of its own.

use super::{tree, ROLE_KEY};
use crate::brain::MapCache;
use crate::zero::behavior::{Blackboard, BotController, ExecuteContext, Node};
use crate::zero::steering::{actuate, Me};
use sim::rng::VieRng;
use sim::ship::Input;
use sim::world::World;

/// One Base Duel bot.
pub struct BaseDuelBrain {
    tree: Node,
    pub bb: Blackboard,
    pub bot: BotController,
    was_alive: bool,
}

impl BaseDuelBrain {
    /// A bot of `role` (`super::ROLE_ANCHOR` / `ROLE_RUSHER`).
    pub fn new(role: i32) -> Self {
        let mut bb = Blackboard::default();
        bb.set(ROLE_KEY, role);
        Self {
            tree: tree(),
            bb,
            bot: BotController::default(),
            was_alive: false,
        }
    }

    /// This tick's keys for player `me`: nothing while dead or gone; else
    /// the tree runs and the steering becomes movement keys.
    pub fn think(
        &mut self,
        world: &World,
        me: u16,
        cache: &mut MapCache,
        rng: &mut VieRng,
    ) -> Input {
        self.bot.last_input = self.bot.input;
        self.bot.input = Input::NONE;
        self.bot.steering.reset();
        let Some(p) = world.players.get(me as usize) else {
            return Input::NONE;
        };
        if p.left || !p.in_game || p.spectating || p.is_dead() {
            self.was_alive = false;
            self.bot.energy.update(world, rng);
            return Input::NONE;
        }
        if !self.was_alive {
            // A new life: the old path belongs to the old one.
            self.was_alive = true;
            self.bot.mover.path.clear();
        }
        if let Some(m) = Me::read(world, me) {
            self.bot.mover.observe(world, &m);
        }
        self.bot.energy.update(world, rng);
        let duel = cache.duel;
        let mut ctx = ExecuteContext {
            bb: &mut self.bb,
            world,
            me,
            bot: &mut self.bot,
            cache,
            tw: None,
            duel,
            rng,
            dt: 0.01,
        };
        self.tree.execute(&mut ctx);
        let mut input = self.bot.input;
        if let Some(m) = Me::read(world, me) {
            actuate(&m, &self.bot.steering, &mut input);
        }
        self.bot.input = input;
        input
    }
}
