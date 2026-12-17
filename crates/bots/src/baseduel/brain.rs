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
/// A nearly stopped anchor thrusts while turning when its way is within
/// about 70 degrees of its nose or tail.
pub const TURN_THRUST_DOT: f32 = 0.35;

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
        {
            let mut s = self.state.borrow_mut();
            s.steer.reset();
            s.holding_tile = false;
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
            if !rusher_spacing_off(&self.bb) {
                keep_apart(world, me, &m, &mut s.steer);
            }
            let mut keys = s.steer.steer(&m, MARVIN_FRAME, s.ov);
            // An anchor never sits still (owner, 2026-12-16): Marvin turns
            // on the spot until it faces its way before thrusting, and can
            // spin against a wall. Nearly stopped, the anchor turns
            // whichever end (nose or tail) is nearer its way, and thrusts
            // that way as soon as it is roughly lined up.
            let anchor = self.bb.value::<i32>(ROLE_KEY) == Some(super::ROLE_ANCHOR);
            if anchor
                && !s.holding_tile
                && m.velocity.length() < super::movement::STILL_SPEED
                && s.steer.delta.length_sq() > 0.0
            {
                keys = unstick_keys(m.heading, crate::zero::math::normalize(s.steer.delta));
            }
            // Facing the enemy it sees, the anchor backs off nose first to
            // it and can aim its bombs (set by `AnchorBombNode`).
            if let Some(enemy) = s.face_enemy {
                // Only while moving: nearly stopped, never sitting still
                // comes first (the unstick keys above).
                // Only while backing off (owner, 2026-12-16: keep our fast
                // travel through the base as it was).
                if anchor
                    && s.ov == Override::Reverse
                    && s.steer.delta.length_sq() > 0.0
                    && m.velocity.length() >= super::movement::STILL_SPEED
                {
                    let to_enemy = crate::zero::math::normalize(enemy - m.position);
                    let way = crate::zero::math::normalize(s.steer.delta);
                    if let Some(k) = face_enemy_keys(m.heading, to_enemy, way) {
                        keys = k;
                    }
                }
            }
            s.face_enemy = None;
            let energy = {
                let sh = &p.ship;
                sh.energy as f32 / sh.max_energy.max(1) as f32
            };
            if afterburner_wanted(
                keys.forward || keys.backward,
                energy,
                nearest_enemy(world, me),
                anchor && s.ov == Override::Reverse,
            ) {
                input.afterburner = true;
            }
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

/// Movement keys for a nearly stopped anchor wanting to go `way`: turn the
/// nearer end of the ship (nose or tail) toward it, thrust that end's way
/// once within about 70 degrees.
pub fn unstick_keys(heading: Vector2f, way: Vector2f) -> Input {
    let mut keys = Input::NONE;
    let along = heading.dot(way);
    let end = if along >= 0.0 {
        heading
    } else {
        heading * -1.0
    };
    let cross = end.x * way.y - end.y * way.x;
    let aligned = end.dot(way);
    // Screen y points down: a negative cross means "turn left".
    if aligned < UNSTICK_ALIGNED {
        if cross < 0.0 {
            keys.left = true;
        } else {
            keys.right = true;
        }
    }
    if along > TURN_THRUST_DOT {
        keys.forward = true;
    } else if along < -TURN_THRUST_DOT {
        keys.backward = true;
    }
    keys
}

/// The afterburner (not in Marvin): on while thrusting with at least
/// [`AFTERBURNER_ENERGY`] of full energy and no enemy within
/// [`AFTERBURNER_CLEAR`] tiles (bdl finals replay: league players burn
/// when the way is clear), or while the anchor backs off (owner,
/// 2026-12-16: retreat "as quickly as possible").
pub fn afterburner_wanted(
    thrusting: bool,
    energy: f32,
    nearest_enemy: f32,
    anchor_backing: bool,
) -> bool {
    thrusting
        && energy >= AFTERBURNER_ENERGY
        && (nearest_enemy > AFTERBURNER_CLEAR || anchor_backing)
}

pub const AFTERBURNER_ENERGY: f32 = 0.5;
pub const AFTERBURNER_CLEAR: f32 = 40.0;

/// Straight-line distance (tiles) from player `me` to the nearest living
/// enemy duelist (`f32::MAX` with none).
fn nearest_enemy(world: &World, me: u16) -> f32 {
    let Some(p) = world.players.get(me as usize) else {
        return f32::MAX;
    };
    world
        .players
        .iter()
        .filter(|q| {
            !q.left
                && q.in_game
                && !q.spectating
                && !q.is_dead()
                && q.frequency != p.frequency
                && q.frequency <= 1
        })
        .map(|q| {
            ((q.ship.x - p.ship.x) as f32).hypot((q.ship.y - p.ship.y) as f32)
                / sim::UNITS_PER_TILE as f32
        })
        .fold(f32::MAX, f32::min)
}

/// League anchors back off facing the enemy rather than turning round
/// (bdl finals replay, owner 2026-12-16: backwards over half the time
/// they move). When the way to go runs along the line to the enemy
/// (within about 45 degrees, either direction), keys that turn the nose to
/// the enemy and thrust forward or back along the way; `None` when the way
/// runs across that line (a corner), where the path's own steering is
/// kept.
pub fn face_enemy_keys(heading: Vector2f, to_enemy: Vector2f, way: Vector2f) -> Option<Input> {
    if to_enemy.dot(way).abs() < FACE_ENEMY_DOT {
        return None;
    }
    let mut keys = Input::NONE;
    let cross = heading.x * to_enemy.y - heading.y * to_enemy.x;
    if heading.dot(to_enemy) < UNSTICK_ALIGNED {
        if cross < 0.0 {
            keys.left = true;
        } else {
            keys.right = true;
        }
    }
    let along = heading.dot(way);
    if along > TURN_THRUST_DOT {
        keys.forward = true;
    } else if along < -TURN_THRUST_DOT {
        keys.backward = true;
    }
    Some(keys)
}

/// The way must run within about 45 degrees of the enemy's line.
pub const FACE_ENEMY_DOT: f32 = 0.7;

/// Lined up closely enough to stop turning (cosine of about 9 degrees).
pub const UNSTICK_ALIGNED: f32 = 0.988;

fn rusher_spacing_off(bb: &Blackboard) -> bool {
    bb.value::<i32>(ROLE_KEY) == Some(super::ROLE_ANCHOR)
}

/// Rushers stay at least this far (tiles) from each other: a bomb's blast
/// (the arena's `BombExplodePixels`), and never under 5 tiles, the gap
/// league rushers keep (bdl finals replay, owner 2026-12-16).
pub const MIN_SPACING: f32 = 5.0;
pub fn spacing(world: &World) -> f32 {
    (world.arena.weapons.bomb_explode_pixels as f32 / 16.0).max(MIN_SPACING)
}

/// Keep rushers apart (owner, 2026-12-16; not in Marvin): bots that detach
/// together otherwise make identical moves and die to one bomb. Each
/// teammate nearer than [`spacing`] pushes us away, harder the nearer it
/// is; two on the same spot part sideways by id.
pub fn keep_apart(world: &World, me: u16, m: &MMe, steer: &mut super::steer::MSteer) {
    let Some(p) = world.players.get(me as usize) else {
        return;
    };
    let gap = spacing(world);
    let mut push = Vector2f::default();
    for q in &world.players {
        if q.id == me || q.left || !q.in_game || q.spectating || q.is_dead() {
            continue;
        }
        if q.frequency != p.frequency || q.attached_to.is_some() {
            continue;
        }
        let at = crate::zero::steering::to_tiles(q.ship.x, q.ship.y);
        let d = m.position.distance(at);
        if d >= gap {
            continue;
        }
        let away = if d > 0.01 {
            crate::zero::math::normalize(m.position - at)
        } else {
            let side = crate::zero::math::perpendicular(m.heading);
            if me < q.id {
                side
            } else {
                side * -1.0
            }
        };
        push += away * ((gap - d) / gap) * m.max_speed;
    }
    steer.delta += push;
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::baseduel::steer::MSteer;
    use crate::baseduel::testkit::*;
    use crate::baseduel::{ROLE_ANCHOR, ROLE_RUSHER};
    use sim::settings::ShipKind::*;

    #[test]
    fn unstick_keys_use_nearer_end() {
        use crate::zero::math::v2;
        // Facing right, way up-right: nose turns left, thrust forward.
        let k = unstick_keys(v2(1.0, 0.0), crate::zero::math::normalize(v2(1.0, -1.0)));
        assert!(k.left && k.forward && !k.backward);
        // Facing right, way left: tail already lined up, thrust backward.
        let k = unstick_keys(v2(1.0, 0.0), v2(-1.0, 0.0));
        assert!(!k.left && !k.right && k.backward);
        // Facing right, way straight down: turn, no thrust yet.
        let k = unstick_keys(v2(1.0, 0.0), v2(0.0, 1.0));
        assert!((k.left || k.right) && !k.forward && !k.backward);
    }

    #[test]
    fn afterburner_on_the_way_and_when_the_anchor_backs_off() {
        // League players burn when the way is clear (bdl finals replay:
        // the fastest tenth of rusher travel is at afterburner speed).
        assert!(afterburner_wanted(true, 0.9, 60.0, false), "clear way");
        assert!(!afterburner_wanted(true, 0.9, 20.0, false), "enemy near");
        assert!(
            !afterburner_wanted(false, 0.9, 60.0, false),
            "not thrusting"
        );
        assert!(!afterburner_wanted(true, 0.3, 60.0, false), "low energy");
        // Owner, 2026-12-16: the anchor retreats as quickly as possible.
        assert!(
            afterburner_wanted(true, 0.9, 10.0, true),
            "anchor backing off"
        );
    }

    #[test]
    fn anchor_backs_away_nose_to_the_enemy() {
        use crate::zero::math::v2;
        // Enemy to the right, backing off to the left, facing it: reverse.
        let k = face_enemy_keys(v2(1.0, 0.0), v2(1.0, 0.0), v2(-1.0, 0.0)).unwrap();
        assert!(k.backward && !k.forward && !k.left && !k.right);
        // Facing away from the enemy while backing off: turn to face it.
        let k = face_enemy_keys(v2(-1.0, 0.0), v2(1.0, 0.0), v2(-1.0, 0.0)).unwrap();
        assert!(k.left || k.right);
        // Coming forward toward it, facing it: thrust forward.
        let k = face_enemy_keys(v2(1.0, 0.0), v2(1.0, 0.0), v2(1.0, 0.0)).unwrap();
        assert!(k.forward && !k.backward);
        // The way runs across the enemy's line (a corner): leave steering be.
        assert!(face_enemy_keys(v2(1.0, 0.0), v2(1.0, 0.0), v2(0.0, 1.0)).is_none());
    }

    #[test]
    fn rushers_on_one_spot_part_sideways() {
        let w = world(&[(Spider, 0, (120, 111)), (Spider, 0, (120, 111))]);
        let (mut a, mut b) = (MSteer::default(), MSteer::default());
        keep_apart(&w, 0, &MMe::read(&w, 0).unwrap(), &mut a);
        keep_apart(&w, 1, &MMe::read(&w, 1).unwrap(), &mut b);
        assert!(a.delta.length() > 0.0);
        assert!(
            a.delta.dot(b.delta) < 0.0,
            "opposite ways: {:?} {:?}",
            a.delta,
            b.delta
        );
    }

    #[test]
    fn rushers_keep_league_spacing() {
        // The bdl finals replay: rushers keep about 5 tiles from the
        // nearest teammate (owner, 2026-12-16).
        // The league's small bomb blast (BombExplodePixels 18).
        let mut w = world(&[(Spider, 0, (120, 111)), (Spider, 0, (124, 111))]);
        w.arena.weapons.bomb_explode_pixels = 18;
        assert_eq!(spacing(&w), 5.0);
        let mut a = MSteer::default();
        keep_apart(&w, 0, &MMe::read(&w, 0).unwrap(), &mut a);
        assert!(a.delta.x < 0.0, "4 tiles apart is too close: {:?}", a.delta);
    }

    #[test]
    fn rushers_far_apart_left_alone() {
        let w = world(&[(Spider, 0, (110, 111)), (Spider, 0, (130, 111))]);
        let mut a = MSteer::default();
        keep_apart(&w, 0, &MMe::read(&w, 0).unwrap(), &mut a);
        assert_eq!(a.delta, Vector2f::default());
    }

    #[test]
    fn rushers_detaching_together_spread_out() {
        // Two rushers on one spot, same keys from the tree: after a second
        // they are more than a bomb's blast apart.
        let mut w = world(&[
            (Spider, 0, (125, 111)),
            (Spider, 0, (125, 111)),
            (Warbird, 1, (148, 140)),
        ]);
        let mut cache = MapCache::default();
        cache.duel = playing();
        let mut bots = [
            BaseDuelBrain::new(ROLE_RUSHER, Skill::Normal),
            BaseDuelBrain::new(ROLE_RUSHER, Skill::Normal),
        ];
        let mut rng = VieRng::new(1);
        for _ in 0..150 {
            let i0 = bots[0].think(&w, 0, &mut cache, &mut rng);
            let i1 = bots[1].think(&w, 1, &mut cache, &mut rng);
            w.step(&[i0, i1, Input::NONE]);
        }
        let a = MMe::read(&w, 0).unwrap().position;
        let b = MMe::read(&w, 1).unwrap().position;
        assert!(a.distance(b) >= 2.5, "{a:?} {b:?}");
    }

    #[test]
    fn anchor_holds_its_own_safe_tile_when_pushed_back() {
        // Owner, 2026-12-16: pushed back to its warp-in (safe) tile, the
        // anchor stays on it so teammates can attach there and break out,
        // until it is safe to push out again.
        let mut w = world(&[(Terrier, 0, (106, 111)), (Warbird, 1, (125, 111))]);
        w.map.set(106, 111, sim::map::TILE_SAFE);
        let mut cache = MapCache::default();
        cache.duel = playing();
        let mut bot = BaseDuelBrain::new(ROLE_ANCHOR, Skill::Normal);
        let mut rng = VieRng::new(1);
        // Keep the enemy alive: the test is about where the anchor stays.
        w.arena.weapons.bomb_damage_level = 0;
        w.arena.weapons.bullet_damage_level = 0;
        w.arena.weapons.bullet_damage_upgrade = 0;
        let home = crate::zero::math::v2(106.5, 111.5);
        let mut furthest = 0.0f32;
        for t in 0..1000 {
            let i = bot.think(&w, 0, &mut cache, &mut rng);
            w.step(&[i, Input::NONE]);
            if t > 100 {
                furthest = furthest.max(MMe::read(&w, 0).unwrap().position.distance(home));
            }
        }
        assert!(furthest < 1.5, "left its tile: {furthest}");
        // The enemy gone far back: push out again.
        place(&mut w, 1, (148, 148));
        for _ in 0..300 {
            let i = bot.think(&w, 0, &mut cache, &mut rng);
            w.step(&[i, Input::NONE]);
        }
        let x = MMe::read(&w, 0).unwrap().position.x;
        assert!(x > 112.0, "stayed home with the way clear: {x}");
    }

    /// Longest run of nearly still ticks for anchor 0 with an enemy at
    /// `enemy` over `ticks`, and the furthest it got toward the enemy end
    /// of the route (largest x + y).
    fn anchor_run(anchor: (i64, i64), enemy: (i64, i64), ticks: u32) -> (u32, f32) {
        let mut w = world(&[(Terrier, 0, anchor), (Warbird, 1, enemy)]);
        let mut cache = MapCache::default();
        cache.duel = playing();
        let mut bot = BaseDuelBrain::new(ROLE_ANCHOR, Skill::Normal);
        let mut rng = VieRng::new(1);
        let (mut still, mut longest, mut furthest) = (0, 0, 0.0f32);
        for _ in 0..ticks {
            let i = bot.think(&w, 0, &mut cache, &mut rng);
            w.step(&[i, Input::NONE]);
            let m = MMe::read(&w, 0).unwrap();
            furthest = furthest.max(m.position.x + m.position.y);
            if m.velocity.length() < STILL {
                still += 1;
                longest = longest.max(still);
            } else {
                still = 0;
            }
        }
        (longest, furthest)
    }

    #[test]
    fn anchor_keeps_moving_at_a_corner() {
        // On the L's corner with the enemy close down the other leg.
        let (longest, _) = anchor_run((148, 112), (148, 130), 1500);
        assert!(longest < 100, "still for {longest} ticks");
    }

    #[test]
    fn anchor_keeps_moving_in_a_corridor() {
        let (longest, furthest) = anchor_run((125, 111), (148, 120), 1500);
        assert!(longest < 100, "still for {longest} ticks");
        assert!(
            furthest < 125.0 + 111.0 + 8.0,
            "crept toward the enemy: {furthest}"
        );
    }

    /// Nearly still (tiles/s) in the tests above.
    const STILL: f32 = 1.0;
}
