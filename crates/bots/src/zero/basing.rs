//! Translated from zero's Trench Wars basing bots (plushmonkey, MIT
//! licence; see THIRD_PARTY_NOTICES.md): `zones/trenchwars/nodes/`
//! `BaseNode.h`, `FlagNode.h`, `AttachNode.h`, `MoveNode.h` and
//! `zones/trenchwars/basing/` `BasingBehavior.cpp/.h`,
//! `SpiderBehavior.cpp`, `SharkBehavior.cpp`, `TerrierBehavior.cpp`,
//! `JavBehavior.cpp`. Tree for tree, node for node.

use super::behavior::ExecuteResult::*;
use super::behavior::*;
use super::math::*;
use super::nodes::*;
use super::path::Path;
use super::trench::{quadrant_region, FlagroomPartition, Quadrant};
use sim::ship::flags;

const SHIP_WARBIRD: u8 = 0;
const SHIP_JAVELIN: u8 = 1;
const SHIP_SPIDER: u8 = 2;
const SHIP_LEVIATHAN: u8 = 3;
const SHIP_TERRIER: u8 = 4;
const SHIP_WEASEL: u8 = 5;
const SHIP_LANCASTER: u8 = 6;
const SHIP_SHARK: u8 = 7;
const SHIP_SPECTATOR: u8 = SPECTATOR;
const SHIP_NIGHTWASP: u8 = 8;

/// `TrenchWars::SpawnExecuteCooldownKey`.
pub const SPAWN_EXECUTE_COOLDOWN_KEY: &str = "tw_spawn_execute_cooldown";

fn ok(b: bool) -> R {
    if b {
        Success
    } else {
        Failure
    }
}

// =============================================================== BaseNode.h

/// `FindBaseEnemyNode`: the nearest enemy in the base we can fly straight
/// at, within 40 tiles of the middle and above `flag y + 100`.
pub struct FindBaseEnemyNode(pub &'static str);
impl BehaviorNode for FindBaseEnemyNode {
    fn execute(&mut self, ctx: &mut ExecuteContext) -> R {
        let Some(s) = ctx.self_player() else {
            return Failure;
        };
        if s.ship >= SPECTATOR {
            return Failure;
        }
        let Some(tw) = ctx.tw.clone() else {
            return Failure;
        };
        let radius = ctx.ship_settings(s.ship).radius_pixels() as f32 / 16.0;
        let base_start_y = tw.flag_position.y + 100.0;
        const SEARCH_X: f32 = 40.0;
        let mut nearest = None;
        let mut best = 1024.0 * 1024.0;
        let players: Vec<ZPlayer> = ctx.players().collect();
        let map = ctx.zmap();
        for p in players {
            if p.frequency == s.frequency || p.ship >= SPECTATOR {
                continue;
            }
            if p.position.y > base_start_y || (512.0 - p.position.x).abs() > SEARCH_X {
                continue;
            }
            if p.is_respawning() || p.position == Vector2f::default() || !p.synchronized {
                continue;
            }
            let d = s.position.distance_sq(p.position);
            if d > best {
                continue;
            }
            if map
                .cast_ship(s.position, s.frequency as u32, radius, p.position)
                .hit
            {
                continue;
            }
            nearest = Some(p.id);
            best = d;
        }
        let Some(id) = nearest else { return Failure };
        ctx.bb.set(self.0, PlayerRef(id));
        Success
    }
}

/// `EmptyEntranceNode`: Success if no enemy is in the top area or the
/// vertical shaft below the flags.
pub struct EmptyEntranceNode;
impl BehaviorNode for EmptyEntranceNode {
    fn execute(&mut self, ctx: &mut ExecuteContext) -> R {
        let Some(s) = ctx.self_player() else {
            return Failure;
        };
        if s.ship >= SPECTATOR {
            return Failure;
        }
        let Some(tw) = ctx.tw.clone() else {
            return Failure;
        };
        let top = tw.flag_position + v2(0.5, 4.5);
        let top_rect = Rectangle::new(top - v2(8.5, 2.5), top + v2(8.5, 3.5));
        let vertical = Rectangle::new(top - v2(4.0, 3.0), top + v2(4.0, 11.0));
        for p in ctx.players() {
            if p.ship >= SPECTATOR
                || p.is_respawning()
                || p.frequency == s.frequency
                || p.enter_delay > 0.0
            {
                continue;
            }
            if top_rect.contains(p.position) || vertical.contains(p.position) {
                return Failure;
            }
        }
        Success
    }
}

/// `EmptySideAreaNode::Side`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Side {
    West,
    East,
}

/// `EmptySideAreaNode`: Failure if an enemy is in that pocket next to the
/// entrance.
pub struct EmptySideAreaNode(pub Side);
impl BehaviorNode for EmptySideAreaNode {
    fn execute(&mut self, ctx: &mut ExecuteContext) -> R {
        let Some(s) = ctx.self_player() else {
            return Failure;
        };
        if s.ship >= SPECTATOR {
            return Failure;
        }
        let Some(tw) = ctx.tw.clone() else {
            return Failure;
        };
        let f = tw.flag_position + v2(0.5, 0.5);
        let rect = match self.0 {
            Side::West => Rectangle::new(f + v2(-12.0, 14.0), f + v2(-8.0, 24.0)),
            Side::East => Rectangle::new(f + v2(8.0, 14.0), f + v2(12.0, 24.0)),
        };
        for p in ctx.players() {
            if p.ship >= SPECTATOR || p.frequency == s.frequency || p.enter_delay > 0.0 {
                continue;
            }
            if rect.contains(p.position) {
                return Failure;
            }
        }
        Success
    }
}

/// `NearEntranceNode(nearby_threshold)`: our path to the entrance is
/// shorter than this.
pub struct NearEntranceNode(pub f32);
impl BehaviorNode for NearEntranceNode {
    fn execute(&mut self, ctx: &mut ExecuteContext) -> R {
        let Some(s) = ctx.self_player() else {
            return Failure;
        };
        if s.ship >= SPECTATOR {
            return Failure;
        }
        let Some(tw) = ctx.tw.clone() else {
            return Failure;
        };
        let path = ctx.find_recent_path(s.position, tw.entrance_position, s.frequency);
        ok(path.remaining_distance() < self.0)
    }
}

/// `SelectBestEntranceSideNode(partition_key)`: take the entrance route on
/// the side where our team outnumbers the enemy most (as our path).
pub struct SelectBestEntranceSideNode(pub &'static str);
impl SelectBestEntranceSideNode {
    fn nearest_point(path: &Path, position: Vector2f) -> usize {
        let mut last = 1024.0 * 1024.0;
        for (i, p) in path.points.iter().enumerate() {
            let d = p.distance_sq(position);
            if i > 0 && d > last {
                return i - 1;
            }
            last = d;
        }
        0
    }
}
impl BehaviorNode for SelectBestEntranceSideNode {
    fn execute(&mut self, ctx: &mut ExecuteContext) -> R {
        let Some(s) = ctx.self_player() else {
            return Failure;
        };
        if s.ship >= SPECTATOR {
            return Failure;
        }
        let Some(tw) = ctx.tw.clone() else {
            return Failure;
        };
        let Some(partition) = ctx.bb.value::<FlagroomPartition>(self.0) else {
            return Failure;
        };
        let sw = partition.quadrants[Quadrant::SouthWest as usize];
        let se = partition.quadrants[Quadrant::SouthEast as usize];
        let sw_diff = sw.team_count as i32 - sw.enemy_count as i32;
        let se_diff = se.team_count as i32 - se.enemy_count as i32;
        if sw_diff <= 0 && se_diff <= 0 {
            return Failure;
        }
        let path = if se_diff > sw_diff {
            &tw.right_entrance_path
        } else {
            &tw.left_entrance_path
        };
        let index = Self::nearest_point(path, s.position);
        ctx.bot.mover.path = path.clone();
        ctx.bot.mover.path.index = index;
        Success
    }
}

/// `InFlagroomNode(position_key)`.
pub struct InFlagroomNode(pub &'static str);
impl BehaviorNode for InFlagroomNode {
    fn execute(&mut self, ctx: &mut ExecuteContext) -> R {
        let Some(tw) = ctx.tw.as_ref() else {
            return Failure;
        };
        let Some(p) = ctx.bb.value::<Vector2f>(self.0) else {
            return Failure;
        };
        ok(tw.in_flagroom(p))
    }
}
fn in_fr(key: &'static str) -> Node {
    n(InFlagroomNode(key))
}

/// `FlagroomPresenceNode(count)`: more than `count` of our team (counting
/// us) are in the flag room.
pub struct FlagroomPresenceNode(pub u32);
impl BehaviorNode for FlagroomPresenceNode {
    fn execute(&mut self, ctx: &mut ExecuteContext) -> R {
        let Some(s) = ctx.self_player() else {
            return Failure;
        };
        let Some(tw) = ctx.tw.clone() else {
            return Failure;
        };
        let mut count = 0;
        for p in ctx.players() {
            if p.ship >= SPECTATOR || p.frequency != s.frequency || p.enter_delay > 0.0 {
                continue;
            }
            if !tw.in_flagroom(p.position) {
                continue;
            }
            count += 1;
            if count > self.0 {
                return Success;
            }
        }
        Failure
    }
}

/// `SafeFlagroomNode`: no enemy in the flag room.
pub struct SafeFlagroomNode;
impl BehaviorNode for SafeFlagroomNode {
    fn execute(&mut self, ctx: &mut ExecuteContext) -> R {
        let Some(s) = ctx.self_player() else {
            return Failure;
        };
        if s.ship >= SPECTATOR {
            return Failure;
        }
        let Some(tw) = ctx.tw.clone() else {
            return Failure;
        };
        for p in ctx.players() {
            if p.ship >= SPECTATOR || p.frequency == s.frequency {
                continue;
            }
            if tw.in_flagroom(p.position) {
                return Failure;
            }
        }
        Success
    }
}

/// `FlagroomPartitionNode(output_key)`: who is in each quarter of the room.
pub struct FlagroomPartitionNode(pub &'static str);
impl BehaviorNode for FlagroomPartitionNode {
    fn execute(&mut self, ctx: &mut ExecuteContext) -> R {
        let Some(s) = ctx.self_player() else {
            return Failure;
        };
        if s.ship >= SPECTATOR {
            return Failure;
        }
        let Some(tw) = ctx.tw.clone() else {
            return Failure;
        };
        let mut partition = FlagroomPartition::default();
        for p in ctx.players() {
            if p.ship >= SPECTATOR || p.is_respawning() || !p.synchronized {
                continue;
            }
            if !tw.in_flagroom(p.position) {
                continue;
            }
            let q =
                &mut partition.quadrants[quadrant_region(tw.flag_position, p.position) as usize];
            if p.frequency == s.frequency {
                q.team_count += 1;
            } else {
                q.enemy_count += 1;
            }
        }
        ctx.bb.set(self.0, partition);
        Success
    }
}

// =============================================================== FlagNode.h

/// `BestFlagClaimerNode`: we are the teammate nearest the flags.
pub struct BestFlagClaimerNode;
impl BehaviorNode for BestFlagClaimerNode {
    fn execute(&mut self, ctx: &mut ExecuteContext) -> R {
        let Some(s) = ctx.self_player() else {
            return Failure;
        };
        if s.ship >= SPECTATOR {
            return Failure;
        }
        let flag = ctx.bb.value_or("tw_flag_position", v2(512.0, 269.0));
        let mut best = None;
        let mut best_d = 1024.0 * 1024.0;
        for p in ctx.players() {
            if p.ship >= SPECTATOR || p.frequency != s.frequency {
                continue;
            }
            let d = p.position.distance_sq(flag);
            if d < best_d {
                best_d = d;
                best = Some(p.id);
            }
        }
        ok(best == Some(s.id))
    }
}

// ============================================================= AttachNode.h

/// `BestAttachQueryNode(require_closer_than_self, output_key)`: the
/// teammate with turret room nearest the flags.
pub struct BestAttachQueryNode(pub bool, pub &'static str);
impl BehaviorNode for BestAttachQueryNode {
    fn execute(&mut self, ctx: &mut ExecuteContext) -> R {
        let Some(s) = ctx.self_player() else {
            return Failure;
        };
        if s.ship >= SPECTATOR {
            return Failure;
        }
        let flag = ctx.bb.value_or("tw_flag_position", v2(512.0, 269.0));
        let self_d = s.position.distance_sq(flag);
        let mut best = None;
        let mut best_d = 1024.0 * 1024.0;
        for p in ctx.players() {
            if p.id == s.id || p.ship >= SPECTATOR || p.frequency != s.frequency {
                continue;
            }
            if self.0 && p.position.distance_sq(flag) > self_d {
                continue;
            }
            let limit = ctx.ship_settings(p.ship).weapons.turret_limit as usize;
            if limit == 0 {
                continue;
            }
            if ctx.world.turrets_of(p.id).len() >= limit {
                continue;
            }
            let d = flag.distance_sq(p.position);
            if d < best_d {
                best_d = d;
                best = Some(p.id);
            }
        }
        let Some(id) = best else { return Failure };
        ctx.bb.set(self.1, PlayerRef(id));
        Success
    }
}

/// `CreateBaseAttachTree`.
fn base_attach_tree() -> Node {
    const ATTACH_COOLDOWN: u32 = 100;
    const DETACH_TIMEOUT: u32 = 2000;
    const NEAR_FLAGROOM_DISTANCE: f32 = 50.0;
    sel(vec![
        seq(vec![
            // Attach to teammate if possible.
            inv(n(AttachedQueryNode(Some("self")))),
            distance_threshold("tw_flag_position", NEAR_FLAGROOM_DISTANCE),
            n(TimerExpiredNode("attach_cooldown")),
            n(BestAttachQueryNode(true, "best_attach_player")),
            n(AttachNode("best_attach_player")),
            n(TimerSetNode("attach_cooldown", ATTACH_COOLDOWN)),
            n(TimerSetNode("detach_timeout", DETACH_TIMEOUT)),
        ]),
        seq(vec![
            // Detach after cooldown.
            n(AttachedQueryNode(Some("self"))),
            n(TimerExpiredNode("attach_cooldown")),
            n(DetachNode),
            n(TimerSetNode("attach_cooldown", ATTACH_COOLDOWN)),
        ]),
    ])
}

// =============================================================== MoveNode.h

/// `AfterburnerThresholdNode(off_percent, on_percent)`: burn from full
/// energy down to `off_percent`, then recharge to `on_percent`.
pub struct AfterburnerThresholdNode(pub f32, pub f32);
impl Default for AfterburnerThresholdNode {
    fn default() -> Self {
        Self(0.5, 1.0)
    }
}
impl BehaviorNode for AfterburnerThresholdNode {
    fn execute(&mut self, ctx: &mut ExecuteContext) -> R {
        let Some(s) = ctx.self_player() else {
            return Failure;
        };
        if s.ship >= SPECTATOR {
            return Failure;
        }
        let max = ctx.max_energy();
        if max <= 0.0 {
            return Success;
        }
        let pct = s.energy / max;
        if ctx.bot.last_input.afterburner {
            ctx.bot.input.afterburner = s.energy > max * self.0;
        } else if pct >= self.1 {
            ctx.bot.input.afterburner = true;
        }
        Success
    }
}

// =========================================================== shared bits

/// `Sequence(Success){ AttachedQuery, TimerExpired(attach_cooldown),
/// Detach, TimerSet(attach_cooldown, 100) }`.
fn detach_if_attached() -> Node {
    succ(seq(vec![
        n(AttachedQueryNode(None)),
        n(TimerExpiredNode("attach_cooldown")),
        n(DetachNode),
        n(TimerSetNode("attach_cooldown", 100)),
    ]))
}

/// The usual "find an enemy" sequence.
fn find_enemy() -> Node {
    seq(vec![
        position_query("self_position"),
        n(NearestTargetNode("nearest_target", true)),
        player_position_query("nearest_target", "nearest_target_position"),
    ])
}

fn afterburn_out_of_fr(node: AfterburnerThresholdNode) -> Node {
    succ(seq(vec![inv(in_fr("self_position")), n(node)]))
}

// ======================================================= SpiderBehavior.cpp

mod spider {
    use super::*;
    pub const LEASH_DISTANCE: f32 = 30.0;
    pub const AVOID_TEAM_DISTANCE: f32 = 2.0;

    pub fn defensive_tree() -> Node {
        const REPEL_DISTANCE: f32 = 16.0;
        const LOW_ENERGY_THRESHOLD: f32 = 450.0;
        const NEARBY_ENEMY_THRESHOLD: f32 = 20.0;
        seq(vec![
            succ(seq(vec![
                incoming_damage(REPEL_DISTANCE, "incoming_damage"),
                n(PlayerCurrentEnergyQueryNode("self_energy")),
            ])),
            inv(seq(vec![
                // Don't dodge a very low-energy enemy rushing us.
                n(PlayerEnergyQueryNode(
                    "nearest_target",
                    "nearest_target_energy",
                )),
                inv(scalar_threshold(
                    "nearest_target_energy",
                    LOW_ENERGY_THRESHOLD,
                )),
                inv(distance_threshold2(
                    "nearest_target_position",
                    "self_position",
                    NEARBY_ENEMY_THRESHOLD,
                )),
            ])),
            n(DodgeIncomingDamage(0.4, 16.0, 0.0)),
        ])
    }

    pub fn shoot_tree(target: &'static str) -> Node {
        seq(vec![succ(seq(vec![
            n(AimNode(WeaponType::Bullet, target, "aimshot")),
            n(DynamicPlayerBoundingBoxQueryNode(
                target,
                "target_bounds",
                4.0,
            )),
            n(MoveRectangleNode(
                "target_bounds",
                "aimshot",
                "target_bounds",
            )),
            n(RenderRectNode("target_bounds")),
            sel(vec![
                n(BlackboardSetQueryNode("rushing")),
                n(PlayerEnergyPercentThresholdNode(0.3)),
            ]),
            inv(n(ShipWeaponCooldownQueryNode(WeaponType::Bullet))),
            inv(on_safe_tile()),
            n(ShotVelocityQueryNode(
                WeaponType::Bullet,
                "bullet_fire_velocity",
            )),
            n(RayNode(
                "self_position",
                "bullet_fire_velocity",
                "bullet_fire_ray",
            )),
            n(DynamicPlayerBoundingBoxQueryNode(
                target,
                "target_bounds",
                4.0,
            )),
            n(MoveRectangleNode(
                "target_bounds",
                "aimshot",
                "target_bounds",
            )),
            n(RayRectangleInterceptNode(
                "bullet_fire_ray",
                "target_bounds",
            )),
            n(InputActionNode(InputAction::Bullet)),
        ]))])
    }

    pub fn offensive_tree(target: &'static str, _target_position: &'static str) -> Node {
        const LOW_ENERGY_THRESHOLD: f32 = 450.0;
        seq(vec![
            n(AimNode(WeaponType::Bullet, target, "aimshot")),
            par(vec![
                n(FaceNode("aimshot")),
                n(BlackboardEraseNode("rushing")),
                sel(vec![
                    seq(vec![
                        // Rush a very low-energy target.
                        n(PlayerEnergyQueryNode(target, "nearest_target_energy")),
                        inv(scalar_threshold(
                            "nearest_target_energy",
                            LOW_ENERGY_THRESHOLD,
                        )),
                        n(SeekNode("aimshot", 0.0, DistanceResolve::Static)),
                        n(ScalarNode(1.0, "rushing")),
                    ]),
                    seq(vec![
                        // Back off when our energy is low.
                        inv(n(PlayerEnergyPercentThresholdNode(0.3))),
                        n(SeekNode(
                            "aimshot",
                            LEASH_DISTANCE,
                            DistanceResolve::Dynamic,
                        )),
                    ]),
                    n(SeekNode("aimshot", 0.0, DistanceResolve::Zero)),
                ]),
                n(AvoidTeamNode(AVOID_TEAM_DISTANCE)),
                shoot_tree(target),
            ]),
        ])
    }

    pub fn flagroom_travel() -> Node {
        seq(vec![
            n(PlayerSelfNode("self")),
            position_query("self_position"),
            sel(vec![
                seq(vec![
                    // An enemy met in the base on the way.
                    inv(in_fr("self_position")),
                    n(FindBaseEnemyNode("nearest_target")),
                    player_position_query("nearest_target", "nearest_target_position"),
                    detach_if_attached(),
                    n(AvoidTeamNode(AVOID_TEAM_DISTANCE)),
                    offensive_tree("nearest_target", "nearest_target_position"),
                ]),
                seq(vec![
                    afterburn_out_of_fr(AfterburnerThresholdNode::default()),
                    sel(vec![
                        base_attach_tree(),
                        seq(vec![
                            inv(in_fr("self_position")),
                            go_to("tw_flag_position"),
                            n(RenderPathNode),
                        ]),
                        seq(vec![
                            // We're the nearest to the unclaimed flag: touch it.
                            in_fr("self_position"),
                            n(NearestFlagNode(FlagType::Unclaimed, "nearest_flag")),
                            n(FlagPositionQueryNode(
                                "nearest_flag",
                                "nearest_flag_position",
                            )),
                            n(BestFlagClaimerNode),
                            succ(seq(vec![
                                n(NearestTargetNode("nearest_target", true)),
                                shoot_tree("nearest_target"),
                            ])),
                            sel(vec![
                                seq(vec![
                                    inv(n(ShipTraverseQueryNode("nearest_flag_position"))),
                                    go_to("nearest_flag_position"),
                                ]),
                                n(ArriveNode("nearest_flag_position", 1.25)),
                            ]),
                        ]),
                    ]),
                ]),
            ]),
        ])
    }

    /// `CreateSpiderBasingTree`.
    pub fn tree() -> Node {
        sel(vec![
            flagroom_travel(),
            seq(vec![
                find_enemy(),
                sel(vec![
                    defensive_tree(),
                    seq(vec![
                        in_fr("nearest_target_position"),
                        sel(vec![
                            seq(vec![
                                n(ShipTraverseQueryNode("nearest_target_position")),
                                offensive_tree("nearest_target", "nearest_target_position"),
                            ]),
                            go_to("nearest_target_position"),
                        ]),
                    ]),
                ]),
            ]),
        ])
    }
}

// ======================================================== SharkBehavior.cpp

mod shark {
    use super::*;

    /// `EnemiesAboveNode`.
    pub struct EnemiesAboveNode;
    impl BehaviorNode for EnemiesAboveNode {
        fn execute(&mut self, ctx: &mut ExecuteContext) -> R {
            let Some(s) = ctx.self_player() else {
                return Failure;
            };
            for p in ctx.players() {
                if p.frequency == s.frequency || p.is_respawning() {
                    continue;
                }
                if p.position.y >= s.position.y
                    || !p.synchronized
                    || p.position == Vector2f::default()
                {
                    continue;
                }
                return Success;
            }
            Failure
        }
    }

    /// `QueryMinesNode`: every mine in the arena.
    pub struct QueryMinesNode(pub &'static str);
    impl BehaviorNode for QueryMinesNode {
        fn execute(&mut self, ctx: &mut ExecuteContext) -> R {
            let mines: Vec<MineView> = weapons(ctx)
                .into_iter()
                .filter(|w| {
                    w.alternate && matches!(w.kind, WeaponType::Bomb | WeaponType::ProximityBomb)
                })
                .map(|w| MineView {
                    position: w.position,
                    frequency: w.frequency,
                })
                .collect();
            ctx.bb.set(self.0, mines);
            Success
        }
    }

    fn mine_nearby(mines: &[MineView], p: Vector2f) -> bool {
        mines.iter().any(|m| m.position.distance_sq(p) <= 0.5)
    }

    /// `FlagRequiresMinesNode(mines_key, search_distance, desired_count)`.
    pub struct FlagRequiresMinesNode(pub &'static str, pub f32, pub usize);
    impl BehaviorNode for FlagRequiresMinesNode {
        fn execute(&mut self, ctx: &mut ExecuteContext) -> R {
            let Some(s) = ctx.self_player() else {
                return Failure;
            };
            let Some(mines) = ctx.bb.value::<Vec<MineView>>(self.0) else {
                return Failure;
            };
            let Some(tw) = ctx.tw.clone() else {
                return Failure;
            };
            let sq = self.1 * self.1;
            let count = mines
                .iter()
                .filter(|m| m.frequency == s.frequency)
                .filter(|m| m.position.y <= tw.flag_position.y)
                .filter(|m| m.position.distance_sq(tw.flag_position) <= sq)
                .count();
            ok(count < self.2)
        }
    }

    /// `FindBestMinePositionNode(y_offset, mines_key, output_key)`.
    pub struct FindBestMinePositionNode(pub f32, pub &'static str, pub &'static str);
    impl BehaviorNode for FindBestMinePositionNode {
        fn execute(&mut self, ctx: &mut ExecuteContext) -> R {
            if ctx.self_player().is_none() {
                return Failure;
            }
            let Some(mines) = ctx.bb.value::<Vec<MineView>>(self.1) else {
                return Failure;
            };
            let Some(tw) = ctx.tw.clone() else {
                return Failure;
            };
            let center = tw.flag_position + v2(0.0, self.0);
            let left = center + v2(-2.0, 0.0);
            let right = center + v2(2.0, 0.0);
            for p in [left, center, right] {
                if !mine_nearby(&mines, p) {
                    ctx.bb.set(self.2, p);
                    return Success;
                }
            }
            Success
        }
    }

    pub fn defensive_tree() -> Node {
        seq(vec![
            succ(seq(vec![
                n(RepelDistanceQueryNode("repel_distance")),
                incoming_damage_key("repel_distance", "incoming_damage"),
                n(PlayerCurrentEnergyQueryNode("self_energy")),
            ])),
            succ(seq(vec![
                // Repel when in danger.
                n(ShipWeaponCapabilityQueryNode(WeaponType::Repel)),
                n(TimerExpiredNode("defense_timer")),
                scalar_threshold("incoming_damage", 1.0),
                n(InputActionNode(InputAction::Repel)),
                n(TimerSetNode("defense_timer", 100)),
            ])),
            n(DodgeIncomingDamage(0.1, 16.0, 0.0)),
        ])
    }

    pub fn offensive_tree(_target: &'static str, target_position: &'static str) -> Node {
        const NEAR_ENEMY_MINE_DISTANCE: f32 = 8.0;
        seq(vec![par(vec![
            seq(vec![n(SeekNode(
                target_position,
                0.0,
                DistanceResolve::Static,
            ))]),
            succ(seq(vec![
                // A mine when very close to an enemy and not near our Terrier.
                inv(n(ShipWeaponCooldownQueryNode(WeaponType::Bomb))),
                inv(distance_threshold(
                    target_position,
                    NEAR_ENEMY_MINE_DISTANCE,
                )),
                sel(vec![
                    inv(n(BestAttachQueryNode(false, "nearest_terrier_player"))),
                    seq(vec![
                        player_position_query(
                            "nearest_terrier_player",
                            "nearest_terrier_player_position",
                        ),
                        distance_threshold("nearest_terrier_player_position", 16.0),
                    ]),
                ]),
                sel(vec![
                    seq(vec![
                        n(ShipMineCapableQueryNode),
                        n(InputActionNode(InputAction::Mine)),
                    ]),
                    n(InputActionNode(InputAction::Bomb)),
                ]),
            ])),
        ])])
    }

    pub fn mine_area_behavior() -> Node {
        const FLAG_MINE_DISTANCE: f32 = 4.0;
        const FLAG_DESIRED_MINE_COUNT: usize = 3;
        seq(vec![
            n(ShipMineCapableQueryNode),
            n(QueryMinesNode("mines")),
            detach_if_attached(),
            sel(vec![
                seq(vec![
                    n(FlagRequiresMinesNode(
                        "mines",
                        FLAG_MINE_DISTANCE,
                        FLAG_DESIRED_MINE_COUNT,
                    )),
                    n(FindBestMinePositionNode(-1.5, "mines", "mine_position")),
                ]),
                seq(vec![n(FindBestMinePositionNode(
                    18.0,
                    "mines",
                    "mine_position",
                ))]),
                seq(vec![n(FindBestMinePositionNode(
                    6.0,
                    "mines",
                    "mine_position",
                ))]),
            ]),
            sel(vec![
                seq(vec![
                    n(ShipTraverseQueryNode("mine_position")),
                    n(ArriveNode("mine_position", 1.25)),
                    succ(seq(vec![
                        inv(distance_threshold("mine_position", 0.5)),
                        n(InputActionNode(InputAction::Mine)),
                    ])),
                ]),
                go_to("mine_position"),
            ]),
        ])
    }

    pub fn flagroom_travel() -> Node {
        const NEAR_FLAGROOM_DISTANCE: f32 = 50.0;
        sel(vec![
            defensive_tree(),
            seq(vec![
                // No enemies above us: go mining.
                inv(n(EnemiesAboveNode)),
                inv(distance_threshold(
                    "tw_flag_position",
                    NEAR_FLAGROOM_DISTANCE,
                )),
                succ(n(NearestTargetNode("nearest_target", true))),
                succ(player_position_query(
                    "nearest_target",
                    "nearest_target_position",
                )),
                inv(sel(vec![
                    in_fr("nearest_target_position"),
                    inv(mine_area_behavior()),
                ])),
            ]),
            seq(vec![
                n(PlayerSelfNode("self")),
                position_query("self_position"),
                afterburn_out_of_fr(AfterburnerThresholdNode::default()),
                sel(vec![
                    base_attach_tree(),
                    seq(vec![
                        inv(in_fr("self_position")),
                        go_to("tw_flag_position"),
                        n(RenderPathNode),
                    ]),
                ]),
            ]),
        ])
    }

    /// `CreateSharkBasingTree`.
    pub fn tree() -> Node {
        sel(vec![
            flagroom_travel(),
            seq(vec![
                find_enemy(),
                sel(vec![
                    defensive_tree(),
                    seq(vec![
                        in_fr("nearest_target_position"),
                        sel(vec![
                            seq(vec![
                                n(ShipTraverseQueryNode("nearest_target_position")),
                                offensive_tree("nearest_target", "nearest_target_position"),
                            ]),
                            go_to("nearest_target_position"),
                        ]),
                    ]),
                    mine_area_behavior(),
                ]),
            ]),
        ])
    }
}

// ========================================================== JavBehavior.cpp

pub(crate) mod jav {
    use super::*;
    pub const LEASH_DISTANCE: f32 = 35.0;
    pub const AVOID_TEAM_DISTANCE: f32 = 2.0;

    /// `AimWiggleNode(target_position_key, arc_rads, period)`: sway the
    /// aim side to side (sine of the time) for better shots.
    pub struct AimWiggleNode(pub &'static str, pub f32, pub f32);
    impl BehaviorNode for AimWiggleNode {
        fn execute(&mut self, ctx: &mut ExecuteContext) -> R {
            let Some(s) = ctx.self_player() else {
                return Failure;
            };
            if s.ship >= SPECTATOR {
                return Failure;
            }
            let Some(target) = ctx.bb.value::<Vector2f>(self.0) else {
                return Failure;
            };
            if self.2 <= 0.0 {
                self.2 = 1.0;
            }
            // zero: microseconds / (kTickDurationMicro * 10): tenths of
            // a second.
            let t = ctx.tick() as f32 / 10.0;
            let rads = (t / self.2).sin() * self.1;
            let v = target - s.position;
            let forward = s.position + rotate(v, rads);
            let Some(me) = ctx.me_steer() else {
                return Failure;
            };
            ctx.bot.steering.face(&me, forward);
            Success
        }
    }

    /// `BombRectCollideQuery(trajectory_key, rect_key, required_damage)`:
    /// fire a bomb in our head (zero's own simple simulation, bounces
    /// included) and see if it explodes hard enough on the target.
    pub struct BombRectCollideQuery(pub &'static str, pub &'static str, pub f32);

    struct SimBomb {
        x: u32,
        y: u32,
        vx: i32,
        vy: i32,
        end_tick: u32,
        bounces: u32,
        frequency: u16,
        prox: bool,
        level: u8,
    }

    impl BombRectCollideQuery {
        fn simulate_axis(map: super::super::map::ZMap, w: &mut SimBomb, axis: usize) -> bool {
            let (pos, vel) = if axis == 0 {
                (&mut w.x, &mut w.vx)
            } else {
                (&mut w.y, &mut w.vy)
            };
            let previous = *pos;
            *pos = pos.wrapping_add(*vel as u32);
            if map.is_solid(
                (w.x / 16000) as u16,
                (w.y / 16000) as u16,
                w.frequency as u32,
            ) {
                let (pos, vel) = if axis == 0 {
                    (&mut w.x, &mut w.vx)
                } else {
                    (&mut w.y, &mut w.vy)
                };
                *pos = previous;
                *vel = -*vel;
                return true;
            }
            false
        }
    }

    impl BehaviorNode for BombRectCollideQuery {
        fn execute(&mut self, ctx: &mut ExecuteContext) -> R {
            let Some(s) = ctx.self_player() else {
                return Failure;
            };
            if s.ship >= SPECTATOR {
                return Failure;
            }
            let me = &ctx.world.players[ctx.me as usize];
            let bombs = me.ship.bombs;
            if bombs == 0 {
                return Failure;
            }
            if ctx.bb.value::<Vector2f>(self.0).is_none() {
                return Failure;
            }
            let Some(target_rect) = ctx.bb.value::<Rectangle>(self.1) else {
                return Failure;
            };
            let target_center = target_rect.center();
            // `GetEnemyColliders`.
            let colliders: Vec<Rectangle> = ctx
                .players()
                .filter(|p| p.frequency != s.frequency && p.ship < 8 && !p.is_respawning())
                .map(|p| {
                    let r = ctx.ship_settings(p.ship).radius_pixels() as f32 / 16.0;
                    Rectangle::from_position_radius(p.position, r)
                })
                .collect();
            let heading = s.heading();
            let sset = ctx.ship_settings(s.ship);
            let speed = sset.weapons.bomb_speed as i32;
            let tick = ctx.tick();
            let a = &ctx.world.arena.weapons;
            let mut w = SimBomb {
                x: ((s.position.x * 16.0) as u32).wrapping_mul(1000),
                y: ((s.position.y * 16.0) as u32).wrapping_mul(1000),
                vx: (s.velocity.x * 16.0 * 10.0) as i32 + (heading.x * speed as f32) as i32,
                vy: (s.velocity.y * 16.0 * 10.0) as i32 + (heading.y * speed as f32) as i32,
                end_tick: tick.wrapping_add(a.bomb_alive_time as u32),
                bounces: sset.weapons.bomb_bounce_count as u32,
                frequency: s.frequency,
                prox: false,
                level: 0,
            };
            let map = ctx.zmap();
            let prox_distance = a.proximity_distance as u16;
            let mut explosion = None;
            for i in 0..1000u32 {
                let t = tick.wrapping_add(i);
                let xc = Self::simulate_axis(map, &mut w, 0);
                let yc = Self::simulate_axis(map, &mut w, 1);
                let position = v2(w.x as f32 / 16000.0, w.y as f32 / 16000.0);
                if t.wrapping_sub(w.end_tick) as i32 >= 0 {
                    break;
                }
                if xc || yc {
                    if w.bounces == 0 {
                        explosion = Some(position);
                        break;
                    }
                    w.bounces -= 1;
                }
                // `GetBombCollider`.
                let mut radius = 18.0f32;
                if w.prox {
                    radius = (prox_distance as f32 + w.level as f32) * 18.0;
                }
                radius = (radius - 14.0) / 16.0;
                let pr = position.pixel_rounded();
                let (wmin, wmax) = (pr - v2(radius, radius), pr + v2(radius, radius));
                if colliders
                    .iter()
                    .any(|r| box_box_overlap(r.min, r.max, wmin, wmax))
                {
                    explosion = Some(position);
                    break;
                }
            }
            let Some(at) = explosion else { return Failure };
            // `GetBombDamage`.
            let mut distance = at.distance(target_center) * 16.0 - 2.0;
            if distance < 0.0 {
                distance = 0.0;
            }
            let explode_pixels = (a.bomb_explode_pixels as i32
                + a.bomb_explode_pixels as i32 * (bombs as i32 - 1))
                as f32;
            if explode_pixels <= 0.0 || distance > explode_pixels {
                return Failure;
            }
            let mut bomb_dmg = a.bomb_damage_level / 1000;
            if sset.weapons.emp_bomb {
                bomb_dmg = (bomb_dmg as f32 * (a.ebomb_damage_percent as f32 / 1000.0)) as i32;
            }
            let damage = (explode_pixels - distance) * (bomb_dmg as f32 / explode_pixels);
            ok(damage >= self.2)
        }
    }

    /// `NearestTeamTerrierPosition(output_key, max_distance_check)`.
    pub struct NearestTeamTerrierPosition(pub &'static str, pub f32);
    impl BehaviorNode for NearestTeamTerrierPosition {
        fn execute(&mut self, ctx: &mut ExecuteContext) -> R {
            let Some(s) = ctx.self_player() else {
                return Failure;
            };
            if s.ship >= SPECTATOR {
                return Failure;
            }
            let mut best = None;
            let mut closest = 1024.0 * 1024.0;
            for p in ctx.players() {
                if p.ship != SHIP_TERRIER || p.id == s.id || p.frequency != s.frequency {
                    continue;
                }
                let d = p.position.distance_sq(s.position);
                if d < closest && d <= self.1 * self.1 {
                    closest = d;
                    best = Some(p.position);
                }
            }
            let Some(p) = best else { return Failure };
            ctx.bb.set(self.0, p);
            Success
        }
    }

    pub fn defensive_tree() -> Node {
        seq(vec![n(DodgeIncomingDamage(0.4, 16.0, 0.0))])
    }

    pub fn bullet_shoot_tree(target: &'static str) -> Node {
        seq(vec![seq(vec![
            n(AimNode(WeaponType::Bullet, target, "aimshot")),
            n(DynamicPlayerBoundingBoxQueryNode(
                target,
                "target_bounds",
                4.0,
            )),
            n(MoveRectangleNode(
                "target_bounds",
                "aimshot",
                "target_bounds",
            )),
            n(RenderRectNode("target_bounds")),
            inv(n(ShipWeaponCooldownQueryNode(WeaponType::Bullet))),
            inv(on_safe_tile()),
            n(ShotVelocityQueryNode(
                WeaponType::Bullet,
                "bullet_fire_velocity",
            )),
            n(RayNode(
                "self_position",
                "bullet_fire_velocity",
                "bullet_fire_ray",
            )),
            n(DynamicPlayerBoundingBoxQueryNode(
                target,
                "target_bounds",
                4.0,
            )),
            n(MoveRectangleNode(
                "target_bounds",
                "aimshot",
                "target_bounds",
            )),
            n(RayRectangleInterceptNode(
                "bullet_fire_ray",
                "target_bounds",
            )),
            n(InputActionNode(InputAction::Bullet)),
        ])])
    }

    pub fn bomb_shoot_tree(target: &'static str) -> Node {
        const REQUIRED_EXPLODE_DAMAGE: f32 = 1000.0;
        seq(vec![seq(vec![
            n(DynamicPlayerBoundingBoxQueryNode(
                target,
                "target_bounds",
                2.0,
            )),
            n(RenderRectNode("target_bounds")),
            inv(n(ShipWeaponCooldownQueryNode(WeaponType::Bomb))),
            inv(on_safe_tile()),
            n(ShotVelocityQueryNode(
                WeaponType::Bomb,
                "bomb_fire_velocity",
            )),
            n(BombRectCollideQuery(
                "bomb_fire_velocity",
                "target_bounds",
                REQUIRED_EXPLODE_DAMAGE,
            )),
            n(InputActionNode(InputAction::Bomb)),
        ])])
    }

    pub fn offensive_tree(target: &'static str, target_position: &'static str) -> Node {
        const MAX_BULLET_DISTANCE: f32 = 6.0;
        seq(vec![par(vec![succ(sel(vec![
            bomb_shoot_tree(target),
            seq(vec![
                inv(distance_threshold(target_position, MAX_BULLET_DISTANCE)),
                bullet_shoot_tree(target),
            ]),
        ]))])])
    }

    pub fn flagroom_travel() -> Node {
        const AVOID_TEAM_TRAVEL_RANGE: f32 = 4.0;
        seq(vec![
            n(PlayerSelfNode("self")),
            position_query("self_position"),
            sel(vec![
                seq(vec![
                    inv(in_fr("self_position")),
                    n(FindBaseEnemyNode("nearest_target")),
                    player_position_query("nearest_target", "nearest_target_position"),
                    detach_if_attached(),
                    n(AvoidTeamNode(AVOID_TEAM_DISTANCE)),
                    n(AimNode(WeaponType::Bomb, "nearest_target", "aimshot")),
                    n(FaceNode("aimshot")),
                    n(SeekNode(
                        "aimshot",
                        LEASH_DISTANCE,
                        DistanceResolve::Dynamic,
                    )),
                    offensive_tree("nearest_target", "nearest_target_position"),
                ]),
                seq(vec![
                    n(AvoidTeamNode(AVOID_TEAM_TRAVEL_RANGE)),
                    afterburn_out_of_fr(AfterburnerThresholdNode::default()),
                    sel(vec![
                        base_attach_tree(),
                        seq(vec![
                            inv(in_fr("self_position")),
                            go_to("tw_flag_position"),
                            n(RenderPathNode),
                        ]),
                        seq(vec![
                            in_fr("self_position"),
                            n(NearestFlagNode(FlagType::Unclaimed, "nearest_flag")),
                            n(FlagPositionQueryNode(
                                "nearest_flag",
                                "nearest_flag_position",
                            )),
                            inv(distance_threshold("nearest_flag_position", 12.0)),
                            n(BestFlagClaimerNode),
                            succ(seq(vec![
                                n(NearestTargetNode("nearest_target", true)),
                                bullet_shoot_tree("nearest_target"),
                            ])),
                            sel(vec![
                                seq(vec![
                                    inv(n(ShipTraverseQueryNode("nearest_flag_position"))),
                                    go_to("nearest_flag_position"),
                                ]),
                                n(ArriveNode("nearest_flag_position", 1.25)),
                            ]),
                        ]),
                    ]),
                ]),
            ]),
        ])
    }

    /// `CreateJavelinBasingTree`.
    pub fn tree() -> Node {
        const MAX_DISTANCE_FROM_TERRIER: f32 = 10.0;
        sel(vec![
            flagroom_travel(),
            seq(vec![
                find_enemy(),
                sel(vec![
                    defensive_tree(),
                    seq(vec![
                        in_fr("nearest_target_position"),
                        succ(sel(vec![
                            seq(vec![
                                // Stay near our Terrier.
                                n(NearestTeamTerrierPosition(
                                    "nearest_terrier_position",
                                    MAX_DISTANCE_FROM_TERRIER * 3.0,
                                )),
                                distance_threshold(
                                    "nearest_terrier_position",
                                    MAX_DISTANCE_FROM_TERRIER,
                                ),
                                succ(seq(vec![
                                    n(ShipTraverseQueryNode("nearest_terrier_position")),
                                    n(FaceNode("nearest_target_position")),
                                ])),
                                n(VectorNode("nearest_terrier_position", "best_position")),
                            ]),
                            seq(vec![
                                inv(n(ShipTraverseQueryNode("nearest_target_position"))),
                                n(VectorNode("nearest_target_position", "best_position")),
                            ]),
                        ])),
                        succ(seq(vec![
                            n(ShipTraverseQueryNode("nearest_target_position")),
                            n(AimWiggleNode(
                                "nearest_target_position",
                                50.0f32.to_radians(),
                                1.5,
                            )),
                        ])),
                        go_to("best_position"),
                        offensive_tree("nearest_target", "nearest_target_position"),
                    ]),
                ]),
            ]),
        ])
    }
}

// ====================================================== TerrierBehavior.cpp

mod terrier {
    use super::*;
    pub const LEASH_DISTANCE: f32 = 30.0;

    /// `SafeRectNode(rect_key, damage_threshold)`: enemy weapons in the
    /// rectangle would do no more than this.
    pub struct SafeRectNode(pub &'static str, pub u32);
    impl BehaviorNode for SafeRectNode {
        fn execute(&mut self, ctx: &mut ExecuteContext) -> R {
            let Some(s) = ctx.self_player() else {
                return Failure;
            };
            if s.ship >= SPECTATOR {
                return Failure;
            }
            let Some(rect) = ctx.bb.value::<Rectangle>(self.0) else {
                return Failure;
            };
            let mut total: u32 = 0;
            for w in weapons(ctx) {
                if w.kind == WeaponType::Repel || w.kind == WeaponType::Decoy {
                    continue;
                }
                if w.frequency == s.frequency || !rect.contains(w.position) {
                    continue;
                }
                total = total.wrapping_add(estimated_weapon_damage(ctx, &w) as u32);
                if total > self.1 {
                    return Failure;
                }
            }
            Success
        }
    }

    /// `EscapeBombExplodeQuadrantNode(partition_key)`: if bombs about to
    /// go off would hurt us badly, mark our quarter as overrun.
    pub struct EscapeBombExplodeQuadrantNode(pub &'static str);

    struct FBomb {
        position: Vector2f,
        velocity: Vector2f,
        end_tick: u32,
        bounces: u32,
        frequency: u16,
        kind: WeaponType,
        level: u8,
    }

    impl EscapeBombExplodeQuadrantNode {
        fn simulate_axis(
            map: super::super::map::ZMap,
            w: &mut FBomb,
            dt: f32,
            axis: usize,
        ) -> bool {
            let previous = if axis == 0 {
                w.position.x
            } else {
                w.position.y
            };
            if axis == 0 {
                w.position.x += w.velocity.x * dt;
            } else {
                w.position.y += w.velocity.y * dt;
            }
            if w.kind == WeaponType::Thor {
                return false;
            }
            if map.is_solid(
                super::super::map::fu16(w.position.x.floor()),
                super::super::map::fu16(w.position.y.floor()),
                w.frequency as u32,
            ) {
                if axis == 0 {
                    w.position.x = previous;
                    w.velocity.x = -w.velocity.x;
                } else {
                    w.position.y = previous;
                    w.velocity.y = -w.velocity.y;
                }
                return true;
            }
            false
        }

        fn bomb_explosion(
            ctx: &ExecuteContext,
            mut w: FBomb,
            team: &[Vector2f],
            team_weapon: bool,
            start_tick: u32,
        ) -> Option<Vector2f> {
            let map = ctx.zmap();
            let r = ctx.ship_settings(0).radius_pixels() as f32 / 16.0;
            let pr = v2(r, r);
            let prox_distance = ctx.world.arena.weapons.proximity_distance as f32;
            for i in 0..500u32 {
                let t = start_tick.wrapping_add(i);
                let xc = Self::simulate_axis(map, &mut w, 0.01, 0);
                let yc = Self::simulate_axis(map, &mut w, 0.01, 1);
                if t.wrapping_sub(w.end_tick) as i32 >= 0 {
                    break;
                }
                if xc || yc {
                    if w.bounces == 0 {
                        return Some(w.position);
                    }
                    w.bounces -= 1;
                }
                if team_weapon {
                    continue;
                }
                let mut radius = 18.0f32;
                if w.kind == WeaponType::ProximityBomb {
                    radius = (prox_distance + w.level as f32) * 18.0;
                }
                radius = (radius - 14.0) / 16.0;
                let wp = w.position.pixel_rounded();
                let (wmin, wmax) = (wp - v2(radius, radius), wp + v2(radius, radius));
                if team
                    .iter()
                    .any(|p| box_box_overlap(*p - pr, *p + pr, wmin, wmax))
                {
                    return Some(w.position);
                }
            }
            None
        }

        fn in_dangerous_position(ctx: &ExecuteContext, s: &ZPlayer, damage_amount: f32) -> bool {
            const NEARBY_SQ: f32 = 20.0 * 20.0;
            let team: Vec<Vector2f> = ctx
                .players()
                .filter(|p| {
                    p.ship < 8 && p.frequency == s.frequency && !p.is_respawning() && p.synchronized
                })
                .filter(|p| p.position.distance_sq(s.position) <= NEARBY_SQ)
                .map(|p| p.position)
                .collect();
            let a = &ctx.world.arena.weapons;
            let mut total = 0.0f32;
            let tick = ctx.tick();
            for w in weapons(ctx) {
                if w.kind != WeaponType::Bomb && w.kind != WeaponType::ProximityBomb {
                    continue;
                }
                if w.alternate || w.position.distance_sq(s.position) > NEARBY_SQ {
                    continue;
                }
                let fb = FBomb {
                    position: w.position,
                    velocity: w.velocity,
                    end_tick: w.end_tick,
                    bounces: w.bounces_remaining,
                    frequency: w.frequency,
                    kind: w.kind,
                    level: w.level,
                };
                let Some(at) =
                    Self::bomb_explosion(ctx, fb, &team, w.frequency == s.frequency, tick)
                else {
                    continue;
                };
                let mut bomb_dmg = a.bomb_damage_level;
                if w.kind == WeaponType::Thor {
                    bomb_dmg = bomb_dmg + bomb_dmg * w.level as i32 * w.level as i32;
                }
                bomb_dmg /= 1000;
                if w.emp {
                    bomb_dmg = (bomb_dmg as f32 * (a.ebomb_damage_percent as f32 / 1000.0)) as i32;
                }
                let explode_pixels = (a.bomb_explode_pixels as i32
                    + a.bomb_explode_pixels as i32 * w.level as i32)
                    as f32;
                let delta = absolute(at - s.position) * 16.0;
                let distance = delta.length() - 2.0;
                let damage = (explode_pixels - distance) * (bomb_dmg as f32 / explode_pixels);
                total += damage;
                if total >= damage_amount {
                    return true;
                }
            }
            false
        }
    }

    impl BehaviorNode for EscapeBombExplodeQuadrantNode {
        fn execute(&mut self, ctx: &mut ExecuteContext) -> R {
            let Some(s) = ctx.self_player() else {
                return Failure;
            };
            if s.ship >= SPECTATOR {
                return Failure;
            }
            let Some(tw) = ctx.tw.clone() else {
                return Failure;
            };
            let Some(mut partition) = ctx.bb.value::<FlagroomPartition>(self.0) else {
                return Failure;
            };
            let mut danger = ctx.max_energy() * 0.3;
            if danger > s.energy {
                danger = s.energy;
            }
            if Self::in_dangerous_position(ctx, &s, danger) {
                let q = quadrant_region(tw.flag_position, s.position);
                partition.quadrants[q as usize].enemy_count = 10000;
                ctx.bb.set(self.0, partition);
                return Success;
            }
            Failure
        }
    }

    /// `FindNewSafePositionNode(partition_key, output_key)`: Success with the
    /// centre of a safer neighbouring quarter when ours is overrun.
    pub struct FindNewSafePositionNode(pub &'static str, pub &'static str);
    impl BehaviorNode for FindNewSafePositionNode {
        fn execute(&mut self, ctx: &mut ExecuteContext) -> R {
            let Some(s) = ctx.self_player() else {
                return Failure;
            };
            if s.ship >= SPECTATOR {
                return Failure;
            }
            let Some(tw) = ctx.tw.clone() else {
                return Failure;
            };
            let Some(partition) = ctx.bb.value::<FlagroomPartition>(self.0) else {
                return Failure;
            };
            let index = quadrant_region(tw.flag_position, s.position) as usize;
            let cur = partition.quadrants[index];
            let q1 = partition.quadrants[(index + 1) % 4];
            // `(index - 1) % 4` on a size_t: index 0 wraps to a huge number
            // whose remainder by 4 is 3.
            let i2 = index.wrapping_sub(1) % 4;
            let q2 = partition.quadrants[i2];
            let dc = cur.enemy_count as i32 - cur.team_count as i32;
            let d1 = q1.enemy_count as i32 - q1.team_count as i32;
            let d2 = q2.enemy_count as i32 - q2.team_count as i32;
            if cur.enemy_count == 0 || (dc < d1 && dc < d2) {
                return Failure;
            }
            let new_region = if d1 < d2 {
                Quadrant::from_index((index + 1) % 4)
            } else {
                Quadrant::from_index(i2)
            };
            let offset = match new_region {
                Quadrant::NorthEast => v2(15.0, -5.0),
                Quadrant::NorthWest => v2(-15.0, -5.0),
                Quadrant::SouthWest => v2(-15.0, 5.0),
                Quadrant::SouthEast => v2(15.0, 5.0),
            };
            ctx.bb.set(self.1, tw.flag_position + offset);
            Success
        }
    }

    pub fn defensive_tree() -> Node {
        const INCOMING_DAMAGE_DISTANCE: f32 = 6.0;
        seq(vec![
            succ(seq(vec![
                incoming_damage(INCOMING_DAMAGE_DISTANCE, "incoming_damage"),
                n(PlayerCurrentEnergyQueryNode("self_energy")),
            ])),
            succ(seq(vec![
                // In danger with a portal down: warp to it.
                n(ShipPortalPositionQueryNode),
                scalar_threshold_key("incoming_damage", "self_energy"),
                n(TimerExpiredNode("defense_timer")),
                n(InputActionNode(InputAction::Warp)),
                n(TimerSetNode("defense_timer", 100)),
            ])),
            n(DodgeIncomingDamage(0.1, 16.0, 0.0)),
        ])
    }

    pub fn burst_sequence() -> Node {
        seq(vec![succ(seq(vec![
            n(ShipWeaponCapabilityQueryNode(WeaponType::Burst)),
            inv(n(ShipWeaponCooldownQueryNode(WeaponType::Bomb))),
            n(BurstAreaQueryNode),
            n(InputActionNode(InputAction::Burst)),
        ]))])
    }

    pub fn offensive_tree(
        target: &'static str,
        target_position: &'static str,
        enemy_distance_threshold: f32,
    ) -> Node {
        seq(vec![
            n(AimNode(WeaponType::Bullet, target, "aimshot")),
            par(vec![
                n(FaceNode("aimshot")),
                n(SeekNode(
                    "aimshot",
                    LEASH_DISTANCE,
                    DistanceResolve::Dynamic,
                )),
                succ(seq(vec![
                    inv(distance_threshold(
                        target_position,
                        enemy_distance_threshold,
                    )),
                    burst_sequence(),
                    n(PlayerEnergyPercentThresholdNode(0.9)),
                    n(DynamicPlayerBoundingBoxQueryNode(
                        target,
                        "target_bounds",
                        4.0,
                    )),
                    n(MoveRectangleNode(
                        "target_bounds",
                        "aimshot",
                        "target_bounds",
                    )),
                    n(RenderRectNode("target_bounds")),
                    sel(vec![
                        n(BlackboardSetQueryNode("rushing")),
                        n(PlayerEnergyPercentThresholdNode(0.3)),
                    ]),
                    inv(n(ShipWeaponCooldownQueryNode(WeaponType::Bullet))),
                    inv(n(InputQueryNode(InputAction::Bomb))),
                    inv(on_safe_tile()),
                    n(ShotVelocityQueryNode(
                        WeaponType::Bullet,
                        "bullet_fire_velocity",
                    )),
                    n(RayNode(
                        "self_position",
                        "bullet_fire_velocity",
                        "bullet_fire_ray",
                    )),
                    n(DynamicPlayerBoundingBoxQueryNode(
                        target,
                        "target_bounds",
                        4.0,
                    )),
                    n(MoveRectangleNode(
                        "target_bounds",
                        "aimshot",
                        "target_bounds",
                    )),
                    n(RayRectangleInterceptNode(
                        "bullet_fire_ray",
                        "target_bounds",
                    )),
                    n(InputActionNode(InputAction::Bullet)),
                ])),
            ]),
        ])
    }

    /// `EntranceRushNode`: nearly through an entrance side: push on to the
    /// spot beyond it.
    pub struct EntranceRushNode(pub &'static str);
    impl BehaviorNode for EntranceRushNode {
        fn execute(&mut self, ctx: &mut ExecuteContext) -> R {
            let Some(s) = ctx.self_player() else {
                return Failure;
            };
            if s.ship >= SPECTATOR {
                return Failure;
            }
            let Some(tw) = ctx.tw.clone() else {
                return Failure;
            };
            let f = tw.flag_position + v2(0.5, 0.5);
            let west = Rectangle::new(f + v2(-9.0, 2.0), f + v2(-4.0, 7.0));
            let east = Rectangle::new(f + v2(4.0, 2.0), f + v2(9.0, 7.0));
            if west.contains(s.position) {
                ctx.bb.set(self.0, f + v2(-14.0, 9.0));
                return Success;
            }
            if east.contains(s.position) {
                ctx.bb.set(self.0, f + v2(14.0, 9.0));
                return Success;
            }
            Failure
        }
    }

    pub fn entrance_rush_behavior() -> Node {
        seq(vec![
            n(EntranceRushNode("rush_position")),
            go_to("rush_position"),
        ])
    }

    /// `GetCheckRectNode`.
    pub struct GetCheckRectNode(pub &'static str);
    impl BehaviorNode for GetCheckRectNode {
        fn execute(&mut self, ctx: &mut ExecuteContext) -> R {
            let Some(tw) = ctx.tw.clone() else {
                return Failure;
            };
            let f = tw.flag_position + v2(0.5, 0.5);
            ctx.bb
                .set(self.0, Rectangle::new(f + v2(-8.0, 2.0), f + v2(8.0, 16.0)));
            Success
        }
    }

    fn go_below_entrance(ctx: &mut ExecuteContext) -> R {
        let mut p = ctx.bb.value_or("tw_entrance_position", v2(512.0, 281.0));
        p.y += 8.0;
        GoToNode::run(ctx, p)
    }

    pub fn entrance_behavior() -> Node {
        const NEAR_ENTRANCE_DISTANCE: f32 = 15.0;
        seq(vec![
            position_query("self_position"),
            n(GetCheckRectNode("entrance_rect")),
            n(RectangleContainsNode("entrance_rect", "self_position")),
            n(NearEntranceNode(NEAR_ENTRANCE_DISTANCE)),
            succ(n(DodgeIncomingDamage(0.1, 15.0, 0.0))),
            burst_sequence(),
            sel(vec![
                seq(vec![
                    n(SelectBestEntranceSideNode("partition")),
                    n(FollowPathNode),
                    n(RenderPathNode),
                ]),
                sel(vec![
                    seq(vec![
                        inv(n(EmptyEntranceNode)),
                        exec(go_below_entrance),
                        n(RenderPathNode),
                    ]),
                    seq(vec![
                        inv(n(ShipTraverseQueryNode("tw_entrance_position"))),
                        go_to("tw_entrance_position"),
                        n(RenderPathNode),
                    ]),
                    n(ArriveNode("tw_entrance_position", 1.25)),
                ]),
            ]),
        ])
    }

    /// `GetSafePositionNode(side, output_key)`.
    pub struct GetSafePositionNode(pub Side, pub &'static str);
    impl BehaviorNode for GetSafePositionNode {
        fn execute(&mut self, ctx: &mut ExecuteContext) -> R {
            let Some(tw) = ctx.tw.clone() else {
                return Failure;
            };
            let p = match self.0 {
                Side::West => tw.flag_position + v2(-5.0, 20.0),
                Side::East => tw.flag_position + v2(5.0, 20.0),
            };
            ctx.bb.set(self.1, p);
            Success
        }
    }

    pub fn entrance_wait_behavior() -> Node {
        sel(vec![
            n(EscapeBombExplodeQuadrantNode("partition")),
            seq(vec![
                n(EmptySideAreaNode(Side::West)),
                n(GetSafePositionNode(Side::West, "safe_position")),
                go_to("safe_position"),
            ]),
            seq(vec![
                n(EmptySideAreaNode(Side::East)),
                n(GetSafePositionNode(Side::East, "safe_position")),
                go_to("safe_position"),
            ]),
            seq(vec![go_to("tw_entrance_position")]),
        ])
    }

    /// `GetEntranceShaftRectNode`.
    pub struct GetEntranceShaftRectNode(pub &'static str);
    impl BehaviorNode for GetEntranceShaftRectNode {
        fn execute(&mut self, ctx: &mut ExecuteContext) -> R {
            let Some(tw) = ctx.tw.clone() else {
                return Failure;
            };
            let f = tw.flag_position + v2(0.5, 0.5);
            ctx.bb
                .set(self.0, Rectangle::new(f + v2(-3.0, 2.0), f + v2(3.0, 24.0)));
            Success
        }
    }

    fn below_entrance_position(ctx: &mut ExecuteContext) -> R {
        let Some(s) = ctx.self_player() else {
            return Failure;
        };
        if s.ship >= SPECTATOR {
            return Failure;
        }
        let Some(e) = ctx.bb.value::<Vector2f>("tw_entrance_position") else {
            return Failure;
        };
        if s.position.y > e.y {
            Success
        } else {
            Failure
        }
    }

    pub fn below_entrance_behavior() -> Node {
        const ENTRANCE_NEARBY_DISTANCE: f32 = 24.0;
        const FLAGROOM_PRESENCE_REQUIREMENT: u32 = 2;
        const DANGEROUS_ENTRANCE_DAMAGE: u32 = 2500;
        seq(vec![
            seq(vec![
                position_query("self_position"),
                inv(in_fr("self_position")),
                inv(distance_threshold(
                    "tw_entrance_position",
                    ENTRANCE_NEARBY_DISTANCE,
                )),
                exec(below_entrance_position),
            ]),
            sel(vec![
                seq(vec![
                    sel(vec![
                        seq(vec![
                            n(PlayerFrequencyCountQueryNode("self_freq_size")),
                            inv(n(ScalarThresholdUsize("self_freq_size", 2))),
                        ]),
                        sel(vec![
                            n(SafeFlagroomNode),
                            n(FlagroomPresenceNode(FLAGROOM_PRESENCE_REQUIREMENT)),
                        ]),
                    ]),
                    n(EmptyEntranceNode),
                    n(GetEntranceShaftRectNode("entrance_shaft_rect")),
                    n(SafeRectNode(
                        "entrance_shaft_rect",
                        DANGEROUS_ENTRANCE_DAMAGE,
                    )),
                    go_to("tw_entrance_position"),
                ]),
                succ(sel(vec![
                    n(DodgeIncomingDamage(0.1, 15.0, 0.0)),
                    entrance_wait_behavior(),
                ])),
            ]),
        ])
    }

    pub fn flagroom_travel() -> Node {
        seq(vec![
            n(PlayerSelfNode("self")),
            position_query("self_position"),
            inv(in_fr("self_position")),
            succ(n(DodgeIncomingDamage(0.3, 16.0, 0.0))),
            afterburn_out_of_fr(AfterburnerThresholdNode(0.5, 0.95)),
            go_to("tw_flag_position"),
            n(RenderPathNode),
        ])
    }

    pub fn safe_flagroom_position_tree() -> Node {
        seq(vec![sel(vec![
            seq(vec![
                n(FindNewSafePositionNode("partition", "new_quad_position")),
                go_to("new_quad_position"),
            ]),
            seq(vec![
                n(EscapeBombExplodeQuadrantNode("partition")),
                n(FindNewSafePositionNode("partition", "new_quad_position")),
                go_to("new_quad_position"),
            ]),
        ])])
    }

    pub fn flagroom_behavior() -> Node {
        const NEARBY_ENEMY_THRESHOLD: f32 = 10.0;
        seq(vec![
            find_enemy(),
            succ(seq(vec![
                // A portal in hand but none down: lay one.
                in_fr("self_position"),
                in_fr("nearest_target_position"),
                n(PortalCountThresholdNode(1)),
                inv(n(ShipPortalPositionQueryNode)),
                n(InputActionNode(InputAction::Portal)),
            ])),
            sel(vec![
                defensive_tree(),
                safe_flagroom_position_tree(),
                seq(vec![
                    in_fr("nearest_target_position"),
                    offensive_tree(
                        "nearest_target",
                        "nearest_target_position",
                        NEARBY_ENEMY_THRESHOLD,
                    ),
                ]),
            ]),
        ])
    }

    pub fn idle_behavior() -> Node {
        sel(vec![
            defensive_tree(),
            safe_flagroom_position_tree(),
            n(SeekZeroNode),
        ])
    }

    pub fn xradar_behavior() -> Node {
        const XRADAR_ENERGY_THRESHOLD: f32 = 0.65;
        seq(vec![
            n(ShipCapabilityQueryNode(flags::XRADAR)),
            sel(vec![
                seq(vec![
                    inv(n(PlayerStatusQueryNode(flags::XRADAR))),
                    n(PlayerEnergyPercentThresholdNode(XRADAR_ENERGY_THRESHOLD)),
                    n(InputActionNode(InputAction::XRadar)),
                ]),
                seq(vec![
                    n(PlayerStatusQueryNode(flags::XRADAR)),
                    inv(n(PlayerEnergyPercentThresholdNode(XRADAR_ENERGY_THRESHOLD))),
                    n(InputActionNode(InputAction::XRadar)),
                ]),
            ]),
        ])
    }

    fn pathable_flag(ctx: &mut ExecuteContext) -> R {
        let Some(s) = ctx.self_player() else {
            return Failure;
        };
        if s.ship >= SPECTATOR {
            return Failure;
        }
        let Some(tw) = ctx.tw.clone() else {
            return Failure;
        };
        if ctx
            .find_recent_path(s.position, tw.flag_position, s.frequency)
            .is_empty()
        {
            return Failure;
        }
        Success
    }

    pub fn bad_region_warp_behavior() -> Node {
        const STUCK_TIMER_TICKS: u32 = 500;
        seq(vec![
            position_query("self_position"),
            in_fr("self_position"),
            n(TimerExpiredNode("tw_stuck_detect_timer")),
            inv(exec(pathable_flag)),
            succ(seq(vec![
                succ(seq(vec![
                    n(PlayerStatusQueryNode(flags::XRADAR)),
                    n(InputActionNode(InputAction::XRadar)),
                ])),
                n(PlayerEnergyPercentThresholdNode(1.0)),
                n(WarpNode),
                n(TimerSetNode("tw_stuck_detect_timer", STUCK_TIMER_TICKS)),
            ])),
        ])
    }

    /// `CreateTerrierBasingTree`.
    pub fn tree() -> Node {
        sel(vec![
            bad_region_warp_behavior(),
            seq(vec![
                succ(n(FlagroomPartitionNode("partition"))),
                succ(xradar_behavior()),
                sel(vec![
                    entrance_rush_behavior(),
                    entrance_behavior(),
                    below_entrance_behavior(),
                    flagroom_travel(),
                    flagroom_behavior(),
                    idle_behavior(),
                ]),
            ]),
        ])
    }
}

// ===================================================== BasingBehavior.cpp

/// `BasingBehavior::OnInitialize`: our ship as the asked-for ship (zero's
/// default is a Spider; ours come from the bot lineup), the leash, and
/// the waypoints round the flag room.
pub fn on_initialize(ctx: &mut ExecuteContext) {
    if !ctx.bb.has("request_ship") {
        let ship = ctx.self_player().map_or(2, |s| s.ship as i32);
        ctx.bb.set("request_ship", ship);
    }
    ctx.bb.set("leash_distance", 35.0f32);
    if let Some(tw) = ctx.tw.clone() {
        let f = tw.flag_position;
        ctx.bb.set(
            "waypoints",
            vec![
                f + v2(-17.0, 6.0),
                f + v2(-7.0, -6.0),
                f + v2(18.0, -4.0),
                f + v2(13.0, 11.0),
            ],
        );
        ctx.bb.set("tw_flag_position", tw.flag_position);
        ctx.bb.set("tw_entrance_position", tw.entrance_position);
    }
}

/// `BasingBehavior::CreateTree`.
pub fn tree() -> Node {
    sel(vec![
        seq(vec![
            // Enter the asked-for ship if not already in it.
            inv(n(ShipQueryKey("request_ship"))),
            n(ShipRequestKey("request_ship")),
        ]),
        seq(vec![
            // Do nothing while waiting for the spawn cooldown.
            inv(n(TimerExpiredNode(SPAWN_EXECUTE_COOLDOWN_KEY))),
        ]),
        seq(vec![n(ShipQueryNode(SHIP_WARBIRD)), spider::tree()]),
        seq(vec![n(ShipQueryNode(SHIP_JAVELIN)), jav::tree()]),
        seq(vec![n(ShipQueryNode(SHIP_SPIDER)), spider::tree()]),
        seq(vec![n(ShipQueryNode(SHIP_LEVIATHAN)), jav::tree()]),
        seq(vec![n(ShipQueryNode(SHIP_TERRIER)), terrier::tree()]),
        seq(vec![n(ShipQueryNode(SHIP_WEASEL)), spider::tree()]),
        seq(vec![n(ShipQueryNode(SHIP_LANCASTER)), spider::tree()]),
        seq(vec![n(ShipQueryNode(SHIP_SHARK)), shark::tree()]),
        // The Nightwasp (Spider's settings) flies the Spider tree.
        seq(vec![n(ShipQueryNode(SHIP_NIGHTWASP)), spider::tree()]),
        seq(vec![n(ShipQueryNode(SHIP_SPECTATOR))]),
        seq(vec![
            // Follow set waypoints.
            n(WaypointNode(
                "waypoints",
                "waypoint_index",
                "waypoint_position",
                15.0,
            )),
            sel(vec![
                seq(vec![
                    // Arrive without a path if it's direct.
                    n(ShipTraverseQueryNode("waypoint_position")),
                    n(FaceNode("waypoint_position")),
                    n(ArriveNode("waypoint_position", 1.25)),
                ]),
                seq(vec![go_to("waypoint_position"), n(RenderPathNode)]),
            ]),
        ]),
        // Warp out if all of the above failed (we must be somewhere we
        // can't find a path from).
        seq(vec![n(WarpNode)]),
    ])
}
