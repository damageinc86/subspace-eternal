//! Translated from zero's `zero/behavior/BehaviorTree.h/.cpp`,
//! `Blackboard.h` and `BehaviorBuilder.h/.cpp` (plushmonkey, MIT licence;
//! see THIRD_PARTY_NOTICES.md): the behaviour-tree engine zero's bots run.
//!
//! Differences in form only:
//! - zero's blackboard holds any C++ value (`std::any`); here a [`Value`]
//!   enum holds the kinds zero's Trench Wars trees store. Asking for a key
//!   with the wrong kind gives nothing, as `std::any_cast` failing does.
//! - zero stores `Player*` and `GameFlag*` pointers; here a player's id and
//!   a flag's index, read afresh from the world when used (as following a
//!   pointer gives the player as it is now).
//! - zero builds trees with `BehaviorBuilder`; here [`seq`], [`sel`],
//!   [`par`], [`succ`] and [`inv`] build the same shapes
//!   (`Sequence(CompositeDecorator::Success)` is `succ(seq(..))`).

use super::energy::EnergyTracker;
use super::math::*;
use super::movement::Mover;
use super::path::{find_path, Path};
use super::steering::{Me, Steering};
use super::trench::{FlagroomPartition, TrenchWars};
use crate::brain::MapCache;
use sim::rng::VieRng;
use sim::ship::Input;
use sim::world::World;
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExecuteResult {
    Success,
    Failure,
    Running,
}
use ExecuteResult::*;

/// A mine as `QueryMinesNode` keeps it (zero keeps `Weapon*`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MineView {
    pub position: Vector2f,
    pub frequency: u16,
}

/// A blackboard value.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    F32(f32),
    U32(u32),
    U16(u16),
    I32(i32),
    Usize(usize),
    Bool(bool),
    Vec2(Vector2f),
    Vec2s(Vec<Vector2f>),
    Player(u16),
    Flag(usize),
    Rect(Rectangle),
    Ray(Ray),
    Path(Path),
    Partition(FlagroomPartition),
    Mines(Vec<MineView>),
}

/// A kind of value the blackboard can hold.
pub trait BbType: Sized {
    fn wrap(self) -> Value;
    fn unwrap(v: &Value) -> Option<Self>;
}

macro_rules! bb_type {
    ($t:ty, $v:ident) => {
        impl BbType for $t {
            fn wrap(self) -> Value {
                Value::$v(self)
            }
            fn unwrap(v: &Value) -> Option<Self> {
                match v {
                    Value::$v(x) => Some(x.clone()),
                    _ => None,
                }
            }
        }
    };
}
bb_type!(f32, F32);
bb_type!(u32, U32);
bb_type!(u16, U16);
bb_type!(i32, I32);
bb_type!(usize, Usize);
bb_type!(bool, Bool);
bb_type!(Vector2f, Vec2);
bb_type!(Vec<Vector2f>, Vec2s);
bb_type!(Rectangle, Rect);
bb_type!(Ray, Ray);
bb_type!(Path, Path);
bb_type!(FlagroomPartition, Partition);
bb_type!(Vec<MineView>, Mines);

/// A player (zero's `Player*` on the blackboard).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlayerRef(pub u16);
impl BbType for PlayerRef {
    fn wrap(self) -> Value {
        Value::Player(self.0)
    }
    fn unwrap(v: &Value) -> Option<Self> {
        match v {
            Value::Player(x) => Some(PlayerRef(*x)),
            _ => None,
        }
    }
}

/// A flag (zero's `GameFlag*`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FlagRef(pub usize);
impl BbType for FlagRef {
    fn wrap(self) -> Value {
        Value::Flag(self.0)
    }
    fn unwrap(v: &Value) -> Option<Self> {
        match v {
            Value::Flag(x) => Some(FlagRef(*x)),
            _ => None,
        }
    }
}

/// `Blackboard`.
#[derive(Clone, Debug, Default)]
pub struct Blackboard {
    data: HashMap<&'static str, Value>,
}

impl Blackboard {
    pub fn has(&self, key: &str) -> bool {
        self.data.contains_key(key)
    }
    pub fn set<T: BbType>(&mut self, key: &'static str, value: T) {
        self.data.insert(key, value.wrap());
    }
    pub fn value<T: BbType>(&self, key: &str) -> Option<T> {
        self.data.get(key).and_then(T::unwrap)
    }
    pub fn value_or<T: BbType>(&self, key: &str, or: T) -> T {
        self.value(key).unwrap_or(or)
    }
    pub fn erase(&mut self, key: &str) {
        self.data.remove(key);
    }
    pub fn clear(&mut self) {
        self.data.clear();
    }
}

/// zero's `InputAction`s the Trench Wars trees press.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputAction {
    Afterburner,
    Bullet,
    Bomb,
    Mine,
    Repel,
    Burst,
    Warp,
    Portal,
    XRadar,
}

pub fn set_action(input: &mut Input, action: InputAction, down: bool) {
    match action {
        InputAction::Afterburner => input.afterburner = down,
        InputAction::Bullet => input.bullet = down,
        InputAction::Bomb => input.bomb = down,
        InputAction::Mine => input.mine = down,
        InputAction::Repel => input.repel = down,
        InputAction::Burst => input.burst = down,
        InputAction::Warp => input.warp = down,
        InputAction::Portal => input.portal = down,
        InputAction::XRadar => input.xradar = down,
    }
}

pub fn is_down(input: &Input, action: InputAction) -> bool {
    match action {
        InputAction::Afterburner => input.afterburner,
        InputAction::Bullet => input.bullet,
        InputAction::Bomb => input.bomb,
        InputAction::Mine => input.mine,
        InputAction::Repel => input.repel,
        InputAction::Burst => input.burst,
        InputAction::Warp => input.warp,
        InputAction::Portal => input.portal,
        InputAction::XRadar => input.xradar,
    }
}

/// What zero's `BotController` holds for one bot: steering, current path,
/// keys this tick and last tick, the energy estimates.
#[derive(Clone, Debug, Default)]
pub struct BotController {
    pub steering: Steering,
    pub mover: Mover,
    pub input: Input,
    pub last_input: Input,
    pub energy: EnergyTracker,
    /// A ship (0-7) asked for (zero sends `SendShipRequest`); the runner
    /// changes it.
    pub requested_ship: Option<u8>,
    /// A frequency asked for (zero sends `SendFrequencyChange`).
    pub requested_freq: Option<u16>,
}

/// `ExecuteContext` (with what `ctx.bot` reaches in zero).
pub struct ExecuteContext<'a> {
    pub bb: &'a mut Blackboard,
    pub world: &'a World,
    pub me: u16,
    pub bot: &'a mut BotController,
    pub cache: &'a mut MapCache,
    pub tw: Option<Arc<TrenchWars>>,
    pub rng: &'a mut VieRng,
    pub dt: f32,
}

impl ExecuteContext<'_> {
    /// `GetCurrentTick()`.
    pub fn tick(&self) -> u32 {
        self.world.tick
    }

    /// `player_manager.GetSelf()`.
    pub fn self_player(&self) -> Option<ZPlayer> {
        ZPlayer::read(self.world, self.me, self.me)
    }

    pub fn player(&self, id: u16) -> Option<ZPlayer> {
        ZPlayer::read(self.world, self.me, id)
    }

    /// The player on the blackboard under `key`, if it still exists.
    pub fn bb_player(&self, key: &str) -> Option<Option<ZPlayer>> {
        let r: PlayerRef = self.bb.value(key)?;
        Some(self.player(r.0))
    }

    /// Every player zero's player manager lists (all slots in use).
    pub fn players(&self) -> impl Iterator<Item = ZPlayer> + '_ {
        self.world
            .players
            .iter()
            .filter_map(move |p| ZPlayer::read(self.world, self.me, p.id))
    }

    /// Our ship in zero's units, for steering.
    pub fn me_steer(&self) -> Option<Me> {
        Me::read(self.world, self.me)
    }

    pub fn zmap(&self) -> super::map::ZMap<'_> {
        super::map::ZMap::new(&self.world.map)
    }

    /// `ship_controller.ship.energy`: our maximum energy (points).
    pub fn max_energy(&self) -> f32 {
        self.world
            .players
            .get(self.me as usize)
            .map_or(0.0, |p| (p.ship.max_energy / 1000) as f32)
    }

    /// Our ship's settings.
    pub fn ship_settings(&self, ship: u8) -> &sim::settings::ShipSettings {
        &self.world.ships[(ship as usize).min(8)]
    }

    /// `Pathfinder::FindPath` with our ship's path graph.
    pub fn find_path(&mut self, from: Vector2f, to: Vector2f, frequency: u16) -> Path {
        let Some(p) = self.world.players.get(self.me as usize) else {
            return Path::default();
        };
        let radius_px = self.world.ships[p.kind.index()].radius_pixels();
        let map = super::map::ZMap::new(&self.world.map);
        let (graph, search) = self.cache.zero_graph(&self.world.map, radius_px);
        find_path(graph, search, map, from, to, frequency as u32)
    }

    /// [`Self::find_path`] for questions that may use a recent answer
    /// (see [`MapCache::recent_route`]): our route to the base entrance or
    /// the flag, asked by basing bots every tick.
    pub fn find_recent_path(&mut self, from: Vector2f, to: Vector2f, frequency: u16) -> Path {
        let Some(p) = self.world.players.get(self.me as usize) else {
            return Path::default();
        };
        let radius_px = self.world.ships[p.kind.index()].radius_pixels();
        self.cache.recent_route(
            &self.world.map,
            self.world.tick,
            self.me,
            radius_px,
            from,
            to,
            frequency,
        )
    }

    /// `RegionRegistry::IsConnected` for our ship's radius.
    pub fn regions_connected(&mut self, a: Vector2f, b: Vector2f) -> bool {
        let Some(p) = self.world.players.get(self.me as usize) else {
            return false;
        };
        let radius_px = self.world.ships[p.kind.index()].radius_pixels();
        let (graph, _) = self.cache.zero_graph(&self.world.map, radius_px);
        let c = |v: Vector2f| (super::map::fu16(v.x), super::map::fu16(v.y));
        graph.regions.is_connected(c(a), c(b))
    }
}

/// zero's ship number for "spectating". zero (Continuum) uses 8; here 8
/// is the Nightwasp, our ninth ship (owner, 2026-12-03), so spectating is
/// 9.
pub const SPECTATOR: u8 = 9;

/// A player as zero's player manager knows it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ZPlayer {
    pub id: u16,
    /// 0-7 as zero (Warbird..Shark), 8 the Nightwasp, [`SPECTATOR`] (9)
    /// spectating.
    pub ship: u8,
    pub frequency: u16,
    pub position: Vector2f,
    pub velocity: Vector2f,
    /// Energy in points. zero knows only its own (others are 0: the
    /// server doesn't send them, so zero estimates them with the
    /// [`EnergyTracker`]).
    pub energy: f32,
    pub direction: u8,
    /// `togglables` (stealth, cloak, X-radar, antiwarp: `sim` flags).
    pub togglables: u8,
    pub attach_parent: Option<u16>,
    /// Seconds until the ship comes back (0 = alive).
    pub enter_delay: f32,
    pub bounty: u16,
    pub flags: u16,
    /// zero's `IsSynchronized`: the server is sending us this player's
    /// position (here: within the area the server sends, the radar
    /// range, or ourselves).
    pub synchronized: bool,
}

impl ZPlayer {
    /// Player `id` as `me` knows it; `None` for an empty slot.
    pub fn read(world: &World, me: u16, id: u16) -> Option<ZPlayer> {
        let p = world.players.get(id as usize)?;
        if p.left {
            return None;
        }
        let ship = if p.in_game && !p.spectating {
            p.kind.index() as u8
        } else {
            SPECTATOR
        };
        let s = &p.ship;
        let synchronized = id == me || {
            let a = &world.players[me as usize].ship;
            let dx = (s.x - a.x).abs() / sim::UNITS_PER_PIXEL;
            let dy = (s.y - a.y).abs() / sim::UNITS_PER_PIXEL;
            let r = crate::perceive::RADAR_HALF_PX;
            dx <= r && dy <= r
        };
        Some(ZPlayer {
            id,
            ship,
            frequency: p.frequency,
            position: super::steering::to_tiles(s.x, s.y),
            velocity: super::steering::to_tiles_per_second(s.vx, s.vy),
            energy: if id == me {
                s.energy as f32 / 1000.0
            } else {
                0.0
            },
            direction: s.direction() as u8,
            togglables: s.status,
            attach_parent: p.attached_to,
            enter_delay: p.enter_delay as f32 / 100.0,
            bounty: s.bounty,
            flags: s.flags,
            synchronized,
        })
    }

    /// `Player::GetHeading`.
    pub fn heading(&self) -> Vector2f {
        orientation_to_heading(self.direction)
    }

    /// `Player::IsRespawning`.
    pub fn is_respawning(&self) -> bool {
        self.ship != SPECTATOR && self.enter_delay > 0.0
    }
}

/// `BehaviorNode`.
pub trait BehaviorNode: Send {
    fn execute(&mut self, ctx: &mut ExecuteContext) -> ExecuteResult;
}

pub type Node = Box<dyn BehaviorNode>;

/// `SequenceNode`: runs children in order until one doesn't succeed; a
/// child still running is where the next tick starts.
pub struct SequenceNode {
    children: Vec<Node>,
    running_node_index: usize,
}

impl BehaviorNode for SequenceNode {
    fn execute(&mut self, ctx: &mut ExecuteContext) -> ExecuteResult {
        let mut index = 0;
        if self.running_node_index < self.children.len() {
            index = self.running_node_index;
        }
        while index < self.children.len() {
            let result = self.children[index].execute(ctx);
            if result == Failure {
                self.running_node_index = 0;
                return result;
            } else if result == Running {
                self.running_node_index = index;
                return result;
            }
            index += 1;
        }
        self.running_node_index = 0;
        Success
    }
}

/// `ParallelNode`: runs every child; the result is the first child's
/// result that isn't Success (Success if all succeed).
pub struct ParallelNode {
    children: Vec<Node>,
}

impl BehaviorNode for ParallelNode {
    fn execute(&mut self, ctx: &mut ExecuteContext) -> ExecuteResult {
        let mut result = Success;
        for child in &mut self.children {
            let r = child.execute(ctx);
            if result == Success && r != Success {
                result = r;
            }
        }
        result
    }
}

/// `SelectorNode`: runs children until one succeeds or is running.
pub struct SelectorNode {
    children: Vec<Node>,
}

impl BehaviorNode for SelectorNode {
    fn execute(&mut self, ctx: &mut ExecuteContext) -> ExecuteResult {
        for child in &mut self.children {
            let r = child.execute(ctx);
            if r == Running || r == Success {
                return r;
            }
        }
        Failure
    }
}

/// `SuccessNode`: runs its child, always succeeds.
pub struct SuccessNode(Node);

impl BehaviorNode for SuccessNode {
    fn execute(&mut self, ctx: &mut ExecuteContext) -> ExecuteResult {
        self.0.execute(ctx);
        Success
    }
}

/// `InvertNode`: swaps Success and Failure (Running stays).
pub struct InvertNode(Node);

impl BehaviorNode for InvertNode {
    fn execute(&mut self, ctx: &mut ExecuteContext) -> ExecuteResult {
        match self.0.execute(ctx) {
            Success => Failure,
            Failure => Success,
            r => r,
        }
    }
}

/// `ExecuteNode`: a function as a node (zero passes lambdas).
pub struct ExecuteNode(pub fn(&mut ExecuteContext) -> ExecuteResult);

impl BehaviorNode for ExecuteNode {
    fn execute(&mut self, ctx: &mut ExecuteContext) -> ExecuteResult {
        (self.0)(ctx)
    }
}

pub fn seq(children: Vec<Node>) -> Node {
    Box::new(SequenceNode {
        children,
        running_node_index: 0,
    })
}
pub fn sel(children: Vec<Node>) -> Node {
    Box::new(SelectorNode { children })
}
pub fn par(children: Vec<Node>) -> Node {
    Box::new(ParallelNode { children })
}
/// `CompositeDecorator::Success` / `SuccessChild`.
pub fn succ(n: Node) -> Node {
    Box::new(SuccessNode(n))
}
/// `CompositeDecorator::Invert` / `InvertChild`.
pub fn inv(n: Node) -> Node {
    Box::new(InvertNode(n))
}
pub fn exec(f: fn(&mut ExecuteContext) -> ExecuteResult) -> Node {
    Box::new(ExecuteNode(f))
}
/// Box a node.
pub fn n<T: BehaviorNode + 'static>(node: T) -> Node {
    Box::new(node)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Script {
        results: Vec<ExecuteResult>,
        at: usize,
        runs: std::sync::Arc<std::sync::atomic::AtomicU32>,
    }
    impl BehaviorNode for Script {
        fn execute(&mut self, _: &mut ExecuteContext) -> ExecuteResult {
            self.runs.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let r = self.results[self.at.min(self.results.len() - 1)];
            self.at += 1;
            r
        }
    }

    fn script(results: &[ExecuteResult]) -> (Node, std::sync::Arc<std::sync::atomic::AtomicU32>) {
        let runs = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
        (
            Box::new(Script {
                results: results.to_vec(),
                at: 0,
                runs: runs.clone(),
            }),
            runs,
        )
    }

    fn with_ctx(f: impl FnOnce(&mut ExecuteContext)) {
        let mut w = World::new(sim::map::TileMap::empty());
        w.add_player(sim::settings::ShipKind::Warbird, 0);
        let mut bb = Blackboard::default();
        let mut bot = BotController::default();
        let mut cache = MapCache::new();
        let mut rng = VieRng::new(1);
        let mut ctx = ExecuteContext {
            bb: &mut bb,
            world: &w,
            me: 0,
            bot: &mut bot,
            cache: &mut cache,
            tw: None,
            rng: &mut rng,
            dt: 0.01,
        };
        f(&mut ctx);
    }

    #[test]
    fn sequence_resumes_at_running_child() {
        with_ctx(|ctx| {
            let (a, a_runs) = script(&[Success]);
            let (b, b_runs) = script(&[Running, Success]);
            let mut s = seq(vec![a, b]);
            assert_eq!(s.execute(ctx), Running);
            assert_eq!(s.execute(ctx), Success);
            // The second tick started at the running child: `a` ran once.
            assert_eq!(
                (
                    a_runs.load(std::sync::atomic::Ordering::Relaxed),
                    b_runs.load(std::sync::atomic::Ordering::Relaxed)
                ),
                (1, 2)
            );
        });
    }

    #[test]
    fn parallel_reports_first_non_success() {
        with_ctx(|ctx| {
            let (a, _) = script(&[Success]);
            let (b, _) = script(&[Running]);
            let (c, c_runs) = script(&[Failure]);
            assert_eq!(par(vec![a, b, c]).execute(ctx), Running);
            assert_eq!(
                c_runs.load(std::sync::atomic::Ordering::Relaxed),
                1,
                "every child runs"
            );
        });
    }

    #[test]
    fn selector_invert_success() {
        with_ctx(|ctx| {
            let (a, _) = script(&[Failure]);
            let (b, _) = script(&[Running]);
            assert_eq!(sel(vec![a, b]).execute(ctx), Running);
            let (a, _) = script(&[Running]);
            assert_eq!(inv(a).execute(ctx), Running);
            let (a, _) = script(&[Failure]);
            assert_eq!(succ(a).execute(ctx), Success);
        });
    }

    #[test]
    fn blackboard_types_are_strict() {
        let mut bb = Blackboard::default();
        bb.set("x", 3u32);
        assert_eq!(bb.value::<u32>("x"), Some(3));
        assert_eq!(bb.value::<f32>("x"), None, "wrong kind: nothing");
        assert!(bb.has("x"));
        bb.erase("x");
        assert_eq!(bb.value_or::<u32>("x", 7), 7);
    }
}
