//! A Base Duel bot's brain, run as My-Marvin's `Bot::Update` runs it:
//! steering cleared, the tree run, wall feelers when the next path point
//! is near, then the steering turned into keys and the override cleared.

use super::steer::{MMe, Override};
use super::{tree, Shared, State, NERF_KEY, ROLE_KEY};
use crate::brain::MapCache;
use crate::skill::Skill;
use crate::zero::behavior::{Blackboard, BotController, ExecuteContext, Node};
use crate::zero::math::Vector2f;
use sim::rng::VieRng;
use sim::ship::Input;
use sim::world::World;
use std::cell::RefCell;
use std::rc::Rc;

/// `kNearbyTurn` and `kMaxAvoidDistance` (tiles).
pub const NEARBY_TURN: f32 = 20.0;
pub const MAX_AVOID_DISTANCE: f32 = 35.0;
/// Marvin updates at most 60 times a second; its turn budget per update
/// (`max_turn_this_frame`) is worked out for that frame time.
pub const MARVIN_FRAME: f32 = 1.0 / 60.0;

/// One Base Duel bot.
pub struct BaseDuelBrain {
    tree: Node,
    pub state: Shared,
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

/// A bot on the same tile (±1) this long, alive in the base, is logged
/// as stuck (ticks).
pub const STUCK_TICKS: u32 = 1000;

impl BaseDuelBrain {
    /// A bot of `role` (`super::ROLE_ANCHOR` / `ROLE_RUSHER`); Easy is
    /// Marvin's "Nerf" difficulty.
    pub fn new(role: i32, skill: Skill) -> Self {
        let mut bb = Blackboard::default();
        bb.set(ROLE_KEY, role);
        bb.set(NERF_KEY, skill == Skill::Easy);
        let state: Shared = Rc::new(RefCell::new(State::default()));
        Self {
            tree: tree(&state),
            state,
            bb,
            bot: BotController::default(),
            skill,
            was_alive: false,
            stuck: None,
            stuck_logged: false,
            tagged: None,
        }
    }

    /// This tick's keys for player `me`: nothing while dead or gone.
    pub fn think(
        &mut self,
        world: &World,
        me: u16,
        cache: &mut MapCache,
        rng: &mut VieRng,
    ) -> Input {
        self.bot.last_input = self.bot.input;
        self.bot.input = Input::NONE;
        let Some(p) = world.players.get(me as usize) else {
            return Input::NONE;
        };
        if p.left || !p.in_game || p.spectating || p.is_dead() {
            self.was_alive = false;
            return Input::NONE;
        }
        if !self.was_alive {
            // A new life: the old path belongs to the old one.
            self.was_alive = true;
            self.state.borrow_mut().path.clear();
        }
        self.state.borrow_mut().steer.reset();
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
        log_events(&mut ctx, &self.state, stuck, logged, tagged);
        drop(ctx);
        let map = crate::zero::map::ZMap::new(&world.map);
        let mut input = self.bot.input;
        if let Some(m) = MMe::read(world, me) {
            let mut s = self.state.borrow_mut();
            let near = s
                .path
                .first()
                .is_some_and(|p| p.distance_sq(m.position) < NEARBY_TURN * NEARBY_TURN);
            if near {
                s.steer.avoid_walls(&m, map, MAX_AVOID_DISTANCE);
            }
            let keys = s.steer.steer(&m, MARVIN_FRAME, s.ov);
            s.ov = Override::None;
            input.forward |= keys.forward;
            input.backward |= keys.backward;
            input.left |= keys.left;
            input.right |= keys.right;
        }
        self.bot.input = input;
        input
    }
}

/// Session-log lines: a bot sitting on one tile (±1) for
/// [`STUCK_TICKS`] in the base, and a bot touching the enemy tile.
fn log_events(
    ctx: &mut ExecuteContext,
    state: &Shared,
    stuck: &mut Option<((u16, u16), u32)>,
    logged: &mut bool,
    tagged: &mut Option<Vector2f>,
) {
    let Some(me) = ctx.self_player() else {
        return;
    };
    let tile = (me.position.x as u16, me.position.y as u16);
    let tick = ctx.tick();
    // Sitting on a safe tile is Marvin's anchor holding: not stuck.
    if super::in_center(ctx, me.position) || super::on_safe(ctx, me.position) {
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
    let enemy_tile = state.borrow().enemy_tile;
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
