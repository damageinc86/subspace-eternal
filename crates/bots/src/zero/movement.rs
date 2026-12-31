//! Translated from zero's `zero/behavior/nodes/MoveNode.h` (`GoToNode`,
//! `FollowPathNode`) and the path upkeep in `zero/BotController.cpp`
//! (plushmonkey, MIT licence; see THIRD_PARTY_NOTICES.md).
//!
//! zero keeps the bot's current path in its bot controller and the "stuck"
//! counters on the blackboard; here both live in a [`Mover`], one per bot.
//! The controller's events (doors toggled, bricks dropped or gone, warped,
//! attached, ship changed) are noticed by comparing with what the mover saw
//! last tick.

use super::map::ZMap;
use super::math::*;
use super::path::{find_path, find_path_with, Effort, Graph, Path, Search};
use super::steering::{Me, Steering};
use sim::world::World;

/// How many ticks of bouncing against a wall before the ship counts as
/// stuck (`kStuckTickThreshold`).
pub const STUCK_TICK_THRESHOLD: u32 = 50;
/// Most bounces remembered (`kStuckTickMax`).
pub const STUCK_TICK_MAX: u32 = 100;
/// How long the stuck state may last (`kStuckTickMaxDuration`).
pub const STUCK_TICK_MAX_DURATION: u32 = 400;
/// A jump of more than this many tiles in one tick is a warp, portal or
/// respawn (zero hears `TeleportEvent`).
const TELEPORT_TILES: f32 = 4.0;

/// See [`Mover::go_far`].
const SEARCH_AGAIN: i32 = 15;
/// After a search that found nothing.
const NONE_AGAIN: i32 = 100;
const FAR: Effort = Effort {
    greed: 2.0,
    most: 30_000,
};

/// `TICK_DIFF`.
fn tick_diff(a: u32, b: u32) -> i32 {
    a.wrapping_sub(b) as i32
}

/// One bot's movement memory.
#[derive(Clone, Debug, Default)]
pub struct Mover {
    /// `BotController::current_path`.
    pub path: Path,
    /// Drop the path on any door change, not only a path past doors
    /// (Trench Wars does).
    pub clear_on_doors: bool,
    /// Look for no new path now: go on along the old one, as if none was
    /// found.
    pub hold: bool,
    // Blackboard keys of `FollowPathNode`.
    last_bounce_tick: u32,
    last_bounce_tick_check: u32,
    bounce_count: u32,
    stuck_start_tick: Option<u32>,
    stuck_corner: Option<Vector2f>,
    /// `Player::last_bounce_tick`: the last tick our ship hit a wall.
    player_last_bounce_tick: u32,
    // What was seen last tick, to notice the controller's events.
    seen: Option<Seen>,
    /// [`Self::go_far`]: from when it may search again.
    search_at: Option<u32>,
}

#[derive(Clone, Debug, PartialEq)]
struct Seen {
    doors: u8,
    bricks: Vec<(i64, i64, u16)>,
    position: Vector2f,
    attached: Option<u16>,
    radius: f32,
}

impl Mover {
    /// Once per tick before the tree runs: keep up with wall bounces and
    /// drop the path where zero's bot controller would.
    pub fn observe(&mut self, world: &World, me: &Me) {
        let Some(p) = world.players.get(me.id as usize) else {
            return;
        };
        if p.ship.bounced {
            self.player_last_bounce_tick = world.tick;
        }
        let map = &world.map;
        let now = Seen {
            doors: map.doors_closed,
            bricks: map.bricks.iter().map(|b| (b.x, b.y, b.frequency)).collect(),
            position: me.position,
            attached: p.attached_to,
            radius: me.radius,
        };
        if let Some(old) = self.seen.take() {
            // `DoorToggleEvent`.
            if old.doors != now.doors && (self.path.dynamic || self.clear_on_doors) {
                self.path.clear();
            }
            // `BrickTileEvent`: an enemy brick on our path.
            for b in &now.bricks {
                if !old.bricks.contains(b)
                    && b.2 != me.frequency
                    && self.path.contains(b.0 as i32, b.1 as i32)
                {
                    self.path.clear();
                }
            }
            // `BrickTileClearEvent`.
            if old.bricks.iter().any(|b| !now.bricks.contains(b)) && self.path.dynamic {
                self.path.clear();
            }
            // `TeleportEvent`, `PlayerAttachEvent`, ship change.
            if old.position.distance(now.position) > TELEPORT_TILES
                || (old.attached != now.attached && now.attached.is_some())
                || old.radius != now.radius
            {
                self.path.clear();
            }
        }
        self.seen = Some(now);
    }

    /// `GoToNode::Execute`: (re)build the path to `target` when needed and
    /// follow it. `None` (zero's Failure) when there is no path.
    #[allow(clippy::too_many_arguments)]
    pub fn go_to(
        &mut self,
        me: &Me,
        map: ZMap,
        graph: &mut Graph,
        search: &mut Search,
        target: Vector2f,
        tick: u32,
        steering: &mut Steering,
    ) -> Option<()> {
        let radius = me.radius;
        let freq = me.frequency as u32;
        let mut build = true;
        if !self.path.is_empty() && target.distance_sq(self.path.goal()) <= 3.0 * 3.0 {
            let mut next = self.path.current();
            let mut cast = map.cast_ship(me.position, freq, radius, next);
            // Walk the path backwards to reuse its points.
            while cast.hit && self.path.index > 0 {
                self.path.index -= 1;
                next = self.path.current();
                cast = map.cast_ship(me.position, freq, radius, next);
            }
            if !cast.hit {
                build = false;
            }
        }
        if build && !self.hold {
            // Keep the old path if no new one is found.
            let new_path = find_path(graph, search, map, me.position, target, freq);
            if !new_path.is_empty() {
                self.path = new_path;
            }
        }
        self.follow(me, map, tick, steering)
    }

    /// [`Self::go_to`] for wide open maps and goals that never stand still
    /// (Team versus): a greedy search, not for every small move of a goal
    /// far away, at most every [`SEARCH_AGAIN`] ticks, and only when there
    /// is time for one (`may_search`). Until then the old path will do.
    #[allow(clippy::too_many_arguments)]
    pub fn go_far(
        &mut self,
        me: &Me,
        map: ZMap,
        graph: &mut Graph,
        search: &mut Search,
        target: Vector2f,
        tick: u32,
        may_search: bool,
        steering: &mut Steering,
    ) -> Option<()> {
        let freq = me.frequency as u32;
        let near_enough = (target.distance(me.position) * 0.15).max(3.0);
        let mut build = true;
        if !self.path.is_empty() && target.distance(self.path.goal()) <= near_enough {
            let sees = |p: &Path| !map.cast_ship(me.position, freq, me.radius, p.current()).hit;
            while !sees(&self.path) && self.path.index > 0 {
                self.path.index -= 1;
            }
            build = !sees(&self.path);
        }
        let rested = (self.search_at).is_none_or(|t| tick_diff(tick, t) >= 0);
        if build && rested && may_search {
            let new_path = find_path_with(graph, search, map, me.position, target, freq, FAR);
            let wait = if new_path.is_empty() {
                NONE_AGAIN
            } else {
                self.path = new_path;
                SEARCH_AGAIN
            };
            self.search_at = Some(tick.wrapping_add(wait as u32));
        }
        self.follow(me, map, tick, steering)
    }

    /// `FollowPathNode::Execute`.
    pub fn follow(&mut self, me: &Me, map: ZMap, tick: u32, steering: &mut Steering) -> Option<()> {
        let radius = me.radius;
        let freq = me.frequency as u32;
        if self.path.is_empty() {
            return None;
        }
        if self.path.is_done() {
            return Some(());
        }
        let mut movement_target = self.path.current();
        // Skip points while the next one is in clear view.
        while !self.path.is_on_goal_node() {
            let next = self.path.next();
            if map.cast_ship(me.position, freq, radius, next).hit {
                break;
            }
            self.bounce_count = 0;
            movement_target = self.path.advance();
        }
        if self.path.is_done() {
            self.path.clear();
        }
        if self.path.is_on_goal_node() && self.path.current().distance_sq(me.position) < 2.0 * 2.0 {
            self.path.clear();
        }
        if self.is_stuck(tick) {
            let mut find_nearest = true;
            let mut best = Vector2f::default();
            if let Some(start) = self.stuck_start_tick {
                if tick_diff(tick, start).abs() < 400 {
                    if let Some(c) = self.stuck_corner {
                        best = c;
                        find_nearest = false;
                    }
                }
            }
            if find_nearest {
                let corners = [
                    v2(-radius, -radius),
                    v2(radius, -radius),
                    v2(-radius, radius),
                    v2(radius, radius),
                ];
                let mut best_d = 1024.0 * 1024.0;
                let mut bi = 0;
                for (i, c) in corners.iter().enumerate() {
                    let d = movement_target.distance_sq(me.position + *c);
                    if d < best_d {
                        best_d = d;
                        bi = i;
                    }
                }
                best = corners[bi];
                self.stuck_corner = Some(best);
            }
            // Turn toward the corner nearest the target and push that way
            // (not seek: that would correct for velocity).
            steering.face(me, me.position + best);
            steering.force += best * 1000.0;
        } else {
            let speed_sq = me.velocity.length_sq();
            steering.arrive(me, movement_target, 7.0, 0.15);
            if speed_sq > 8.0 * 8.0 {
                steering.avoid_walls(me, map);
            }
        }
        Some(())
    }

    /// `FollowPathNode::IsStuck`: bouncing off walls tick after tick.
    fn is_stuck(&mut self, tick: u32) -> bool {
        let previous = self.bounce_count;
        if tick != self.last_bounce_tick_check {
            if self.last_bounce_tick != self.player_last_bounce_tick {
                self.bounce_count += 1;
                self.last_bounce_tick = self.player_last_bounce_tick;
            } else {
                if self.bounce_count > 0 {
                    self.bounce_count -= 1;
                }
                if self.bounce_count > STUCK_TICK_MAX {
                    self.bounce_count = STUCK_TICK_MAX;
                }
            }
            self.last_bounce_tick_check = tick;
        }
        if self.bounce_count >= STUCK_TICK_THRESHOLD {
            if previous < STUCK_TICK_THRESHOLD {
                self.stuck_start_tick = Some(tick);
                self.stuck_corner = None;
            }
            let start = self.stuck_start_tick.unwrap_or(0);
            if tick_diff(tick, start) >= STUCK_TICK_MAX_DURATION as i32 {
                self.bounce_count = 0;
                self.stuck_start_tick = None;
                self.stuck_corner = None;
                return false;
            }
        }
        self.bounce_count >= STUCK_TICK_THRESHOLD
    }

    /// `PathDistanceQueryNode` on the current path: distance from `from`
    /// along the points still ahead.
    pub fn path_distance(&self, from: Vector2f) -> f32 {
        let p = &self.path;
        if p.is_empty() || p.index >= p.points.len() - 1 {
            return 0.0;
        }
        let mut previous = from;
        let mut d = 0.0;
        for &c in &p.points[p.index..] {
            d += c.distance(previous);
            previous = c;
        }
        d
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stuck_after_fifty_bounces_and_for_at_most_four_seconds() {
        let mut m = Mover::default();
        let mut stuck_at = None;
        for t in 1..=60u32 {
            m.player_last_bounce_tick = t; // a bounce every tick
            if m.is_stuck(t) && stuck_at.is_none() {
                stuck_at = Some(t);
            }
        }
        assert_eq!(stuck_at, Some(50));
        // Bounces stop: the count drains one per tick.
        let mut t = 61;
        while m.is_stuck(t) {
            t += 1;
        }
        assert_eq!(m.bounce_count, STUCK_TICK_THRESHOLD - 1);
        // Bouncing for ever: released after 400 ticks of being stuck.
        let mut m = Mover::default();
        let mut last_stuck = 0;
        for t in 1..=600u32 {
            m.player_last_bounce_tick = t;
            if m.is_stuck(t) {
                last_stuck = t;
            } else if last_stuck > 0 {
                break;
            }
        }
        assert_eq!(last_stuck, 50 + STUCK_TICK_MAX_DURATION - 1);
    }
}
