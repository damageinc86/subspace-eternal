//! A Base Duel bot's brain: its tree, blackboard and controls. Built like
//! a zero bot's (zero's blackboard, steering, movement and energy guesses,
//! used as they are), but a brain of its own.

use super::combat::{AIM_ERROR_KEY, NERF_KEY};
use super::target::REACTION_KEY;
use super::team::{in_middle, ENEMY_TILE};
use super::{aim_error_radians, tree, ROLE_KEY};
use crate::brain::MapCache;
use crate::skill::Skill;
use crate::zero::behavior::{Blackboard, BotController, ExecuteContext, Node};
use crate::zero::math::Vector2f;
use crate::zero::steering::{actuate, Me};
use sim::rng::VieRng;
use sim::ship::Input;
use sim::world::World;

/// One Base Duel bot.
pub struct BaseDuelBrain {
    tree: Node,
    pub bb: Blackboard,
    pub bot: BotController,
    pub skill: Skill,
    was_alive: bool,
    /// Where we've sat (tile) and since when, for the "stuck" log line.
    stuck: Option<((u16, u16), u32)>,
    stuck_logged: bool,
    /// The enemy tile we last logged touching.
    tagged: Option<Vector2f>,
}

/// The aim error is drawn again this often (ticks).
pub const AIM_REROLL: u32 = 50;
/// A bot on the same tile (±1) this long, alive in the base, is logged
/// as stuck (ticks).
pub const STUCK_TICKS: u32 = 1000;

impl BaseDuelBrain {
    /// A bot of `role` (`super::ROLE_ANCHOR` / `ROLE_RUSHER`).
    pub fn new(role: i32, skill: Skill) -> Self {
        let mut bb = Blackboard::default();
        bb.set(ROLE_KEY, role);
        bb.set(NERF_KEY, skill == Skill::Easy);
        bb.set(REACTION_KEY, skill.reaction_ticks());
        Self {
            tree: tree(),
            bb,
            bot: BotController::default(),
            skill,
            was_alive: false,
            stuck: None,
            stuck_logged: false,
            tagged: None,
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
        if world.tick.is_multiple_of(AIM_REROLL) || !self.bb.has(AIM_ERROR_KEY) {
            let e = aim_error_radians(self.skill.aim_error(rng));
            self.bb.set(AIM_ERROR_KEY, e);
        }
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
        let (stuck, tagged, logged) = (&mut self.stuck, &mut self.tagged, &mut self.stuck_logged);
        log_events(&mut ctx, stuck, logged, tagged);
        let mut input = self.bot.input;
        if let Some(m) = Me::read(world, me) {
            actuate(&m, &self.bot.steering, &mut input);
        }
        self.bot.input = input;
        input
    }
}

/// Session-log lines: a bot sitting on one tile (±1) for
/// [`STUCK_TICKS`] in the base, and a bot touching the enemy tile.
fn log_events(
    ctx: &mut ExecuteContext,
    stuck: &mut Option<((u16, u16), u32)>,
    logged: &mut bool,
    tagged: &mut Option<Vector2f>,
) {
    let Some(me) = ctx.self_player() else {
        return;
    };
    let tile = (me.position.x as u16, me.position.y as u16);
    let tick = ctx.tick();
    if in_middle(ctx, me.position) {
        *stuck = None;
        *logged = false;
    } else {
        match stuck {
            Some((t, since)) if t.0.abs_diff(tile.0) <= 1 && t.1.abs_diff(tile.1) <= 1 => {
                if !*logged && tick.wrapping_sub(*since) >= STUCK_TICKS {
                    *logged = true;
                    ctx.cache
                        .events
                        .push(format!("player {} stuck at {},{}", me.id, tile.0, tile.1));
                }
            }
            _ => {
                *stuck = Some((tile, tick));
                *logged = false;
            }
        }
    }
    let enemy_tile = ctx.bb.value::<Vector2f>(ENEMY_TILE);
    if let Some(t) = enemy_tile {
        if me.position.distance(t) <= 1.0 && *tagged != Some(t) {
            *tagged = Some(t);
            ctx.cache
                .events
                .push(format!("player {} touches the enemy tile", me.id));
        }
    } else {
        *tagged = None;
    }
}
