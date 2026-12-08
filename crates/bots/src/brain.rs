//! One bot's brain: its tree, its memory and its dice.

use crate::behaviours::Behaviour;
use crate::path::Pathfinder;
use crate::reach::Reach;
use crate::sector::FlagRoom;
use crate::skill::Skill;
use crate::steer::{steer, Wish};
use crate::tree::{Blackboard, Ctx, Node};
use crate::zero::map::ZMap;
use crate::zero::path::{Graph as ZGraph, Search as ZSearch};
use crate::zero::steering::Me;
use crate::zero::trench::TrenchWars;
use sim::map::TileMap;
use sim::rng::VieRng;
use sim::ship::Input;
use sim::world::World;
use std::sync::Arc;

/// One bot's brain.
pub struct Brain {
    pub behaviour: Option<Behaviour>,
    /// zero's own basing bot (Trench Wars base behaviours), when this is
    /// one.
    pub zero: Option<ZeroBrain>,
    pub skill: Skill,
    tree: Node,
    pub bb: Blackboard,
    pub(crate) rng: VieRng,
}

impl Brain {
    /// A brain running a built-in behaviour. `seed` makes its dice repeat.
    pub fn new(behaviour: Behaviour, skill: Skill, seed: i32) -> Self {
        let mut b = Self::with_tree(behaviour.tree(), skill, seed);
        b.behaviour = Some(behaviour);
        if let Some(start) = behaviour.zero_start() {
            b.zero = Some(ZeroBrain::starting(start));
        }
        b
    }

    /// A brain running any tree (for tests and future custom behaviours).
    pub fn with_tree(tree: Node, skill: Skill, seed: i32) -> Self {
        Self {
            behaviour: None,
            zero: None,
            skill,
            tree,
            bb: Blackboard::default(),
            rng: VieRng::new(seed),
        }
    }

    /// Decide this tick's keys for player `me`. Nothing while the ship is
    /// dead, gone or not on the map.
    pub fn think(&mut self, world: &World, me: u16, cache: &mut MapCache) -> Input {
        let Some(p) = world.players.get(me as usize) else {
            return Input::NONE;
        };
        if let Some(z) = self.zero.as_mut() {
            return z.think(world, me, cache, &mut self.rng);
        }
        if p.left || !p.in_game || p.is_dead() {
            self.bb.was_alive = false;
            return Input::NONE;
        }
        if !self.bb.was_alive {
            // A new life somewhere else: a turret's post, paths and wanted
            // toggles belong to the old one.
            self.bb.was_alive = true;
            self.bb.goal = None;
            self.bb.path.clear();
            self.bb.path_goal = None;
            self.bb.mover.path.clear();
            self.bb.roam_to = None;
            self.bb.dodge_to = None;
            self.bb.want_multifire = None;
            self.bb.want_antiwarp = None;
        }
        if let Some(m) = Me::read(world, me) {
            self.bb.mover.observe(world, &m);
        }
        for t in self.bb.timers.iter_mut() {
            *t = t.saturating_sub(1);
        }
        self.bb.wish = Wish::default();
        let mut ctx = Ctx {
            world,
            me,
            bb: &mut self.bb,
            rng: &mut self.rng,
            skill: self.skill,
            cache,
        };
        self.tree.run(&mut ctx);
        let me_now = Me::read(world, me);
        steer(&p.ship, me_now.as_ref(), &self.bb.wish)
    }
}

/// A zero Trench Wars behaviour (zero's `BehaviorRepository` entries).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ZeroBehavior {
    Basing,
    Solo,
    Turret,
    Team,
}

impl ZeroBehavior {
    /// Registered as zero's `TwController::CreateBehaviors` does.
    pub const ALL: [ZeroBehavior; 4] = [
        ZeroBehavior::Basing,
        ZeroBehavior::Solo,
        ZeroBehavior::Turret,
        ZeroBehavior::Team,
    ];

    pub fn name(self) -> &'static str {
        match self {
            ZeroBehavior::Basing => "basing",
            ZeroBehavior::Solo => "solo",
            ZeroBehavior::Turret => "turret",
            ZeroBehavior::Team => "team",
        }
    }

    /// `BehaviorRepository::Find` (exact name, as zero).
    pub fn find(name: &str) -> Option<ZeroBehavior> {
        Self::ALL.into_iter().find(|b| b.name() == name)
    }

    fn initialize(self, ctx: &mut crate::zero::behavior::ExecuteContext) {
        use crate::zero::{basing, trench_other as other};
        match self {
            ZeroBehavior::Basing => basing::on_initialize(ctx),
            ZeroBehavior::Solo => other::solo_initialize(ctx),
            ZeroBehavior::Turret => other::turret_initialize(ctx),
            ZeroBehavior::Team => other::team_initialize(ctx),
        }
    }

    fn tree(self) -> crate::zero::behavior::Node {
        use crate::zero::{basing, trench_other as other};
        match self {
            ZeroBehavior::Basing => basing::tree(),
            ZeroBehavior::Solo => other::solo_tree(),
            ZeroBehavior::Turret => other::turret_tree(),
            ZeroBehavior::Team => other::team_tree(),
        }
    }
}

/// A reply a bot sends: privately to someone, or publicly.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reply {
    Private { to: String, text: String },
    Public(String),
}

/// What a command asks of the arena besides replies.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CommandOutcome {
    pub replies: Vec<Reply>,
    /// `!quit`: the bot leaves.
    pub quit: bool,
}

/// One zero Trench Wars bot: its behaviour tree (with the tree's own
/// memory), its blackboard and its bot controller (zero's `ZeroBot` +
/// `BotController`).
pub struct ZeroBrain {
    tree: Option<crate::zero::behavior::Node>,
    /// `behavior_name` ("none" with no tree).
    pub behavior_name: String,
    pub bb: crate::zero::behavior::Blackboard,
    pub bot: crate::zero::behavior::BotController,
    /// The zone's default behaviour is set on the first tick.
    started: bool,
    /// The behaviour set on the first tick (zero's Trench Wars default is
    /// `basing`; the menu's solo and turret bots start in theirs).
    start: ZeroBehavior,
    was_alive: bool,
    /// `!quit` was heard: the runner sends the bot out.
    pub quit: bool,
}

impl Default for ZeroBrain {
    fn default() -> Self {
        Self::new()
    }
}

impl ZeroBrain {
    pub fn new() -> Self {
        Self::starting(ZeroBehavior::Basing)
    }

    /// A zero bot that starts in `start`.
    pub fn starting(start: ZeroBehavior) -> Self {
        let mut bot = crate::zero::behavior::BotController::default();
        // Trench Wars: every door change drops the path
        // (`TrenchWars::HandleEvent(DoorToggleEvent)`).
        bot.mover.clear_on_doors = true;
        Self {
            tree: None,
            behavior_name: String::new(),
            bb: Default::default(),
            bot,
            started: false,
            start,
            was_alive: false,
            quit: false,
        }
    }

    fn with_ctx<T>(
        &mut self,
        world: &World,
        me: u16,
        cache: &mut MapCache,
        rng: &mut VieRng,
        f: impl FnOnce(
            &mut crate::zero::behavior::ExecuteContext,
            &mut Option<crate::zero::behavior::Node>,
            &mut String,
        ) -> T,
    ) -> T {
        let tw = world
            .players
            .get(me as usize)
            .and_then(|p| cache.zero_tw(world, world.ships[p.kind.index()].radius_pixels()));
        let mut ctx = crate::zero::behavior::ExecuteContext {
            bb: &mut self.bb,
            world,
            me,
            bot: &mut self.bot,
            cache,
            tw,
            rng,
            dt: 0.01,
        };
        f(&mut ctx, &mut self.tree, &mut self.behavior_name)
    }

    /// `ZoneController::SetBehavior` / `!behavior`: run the behaviour's
    /// `OnInitialize`, then use its tree.
    fn set_behavior(
        ctx: &mut crate::zero::behavior::ExecuteContext,
        tree: &mut Option<crate::zero::behavior::Node>,
        name: &mut String,
        b: Option<ZeroBehavior>,
    ) {
        match b {
            Some(b) => {
                b.initialize(ctx);
                *tree = Some(b.tree());
                *name = b.name().to_string();
            }
            None => {
                *tree = None;
                *name = "none".to_string();
            }
        }
    }

    /// `ZeroBot::Update` + `BotController::Update` for one tick: keys
    /// cleared, events heard, the energy guesses brought up to date, the
    /// tree run, then the actuator turns the steering into movement keys.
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
        if p.spectating && !p.left {
            // zero's trees start by asking for "request_ship" even while
            // spectating: a `!setship` brings the bot back.
            let spec = crate::zero::behavior::SPECTATOR as i32;
            if let Some(s) = self.bb.value::<i32>("request_ship").filter(|&s| s != spec) {
                self.bot.requested_ship = Some(s as u8);
            }
            self.was_alive = false;
            return Input::NONE;
        }
        if p.left || !p.in_game || p.is_dead() {
            self.was_alive = false;
            self.bot.energy.update(world, rng);
            return Input::NONE;
        }
        if !self.was_alive {
            // `SpawnEvent`: hold off 50 ticks.
            self.was_alive = true;
            self.bb.set(
                crate::zero::basing::SPAWN_EXECUTE_COOLDOWN_KEY,
                world.tick.wrapping_add(50),
            );
        }
        if let Some(m) = Me::read(world, me) {
            self.bot.mover.observe(world, &m);
        }
        self.bot.energy.update(world, rng);
        let start = (!self.started).then_some(self.start);
        self.started = true;
        self.with_ctx(world, me, cache, rng, |ctx, tree, name| {
            if let Some(b) = start {
                // `TwController::CreateBehaviors`: "basing" (or the
                // menu's solo / turret).
                Self::set_behavior(ctx, tree, name, Some(b));
            }
            if let Some(t) = tree.as_mut() {
                t.execute(ctx);
            }
        });
        let mut input = self.bot.input;
        if let Some(m) = Me::read(world, me) {
            crate::zero::steering::actuate(&m, &self.bot.steering, &mut input);
        }
        self.bot.input = input;
        input
    }

    /// `CommandSystem::OnChatPacket` for one chat line heard by this bot.
    /// `level` is the sender's security level.
    #[allow(clippy::too_many_arguments)]
    pub fn hear(
        &mut self,
        world: &World,
        me: u16,
        cache: &mut MapCache,
        rng: &mut VieRng,
        arena_name: &str,
        owner: &str,
        sender: &str,
        level: i32,
        chat: crate::zero::commands::ChatType,
        msg: &str,
    ) -> CommandOutcome {
        use crate::zero::commands::{commands_list, parse, tokenize, Command};
        let locked = self.bb.value_or("CmdLock", false);
        let mut out = CommandOutcome::default();
        let reply = |out: &mut CommandOutcome, text: String| {
            out.replies.push(Reply::Private {
                to: sender.to_string(),
                text,
            })
        };
        for p in parse(msg, chat, level, locked) {
            let arg = p.arg.as_str();
            match p.command {
                Command::Help => {
                    if sender.is_empty() {
                        continue;
                    }
                    reply(
                        &mut out,
                        "-- !commands {.c} -- see command list (pm)".into(),
                    );
                    reply(&mut out, "Code: https://github.com/plushmonkey/zero".into());
                    reply(&mut out, format!("Owner: {owner}"));
                }
                Command::Commands => {
                    if sender.is_empty() {
                        continue;
                    }
                    for line in commands_list(level) {
                        reply(&mut out, line);
                    }
                }
                Command::Behaviors => {
                    reply(&mut out, format!("Current: {}", self.current_behavior()));
                    // zero joins them after "none" (its starting text).
                    let mut output = "none".to_string();
                    for b in ZeroBehavior::ALL {
                        output += ", ";
                        output += b.name();
                    }
                    reply(&mut out, output);
                }
                Command::Behavior => {
                    if arg.is_empty() {
                        reply(&mut out, format!("Current: {}", self.current_behavior()));
                        continue;
                    }
                    let found = if arg == "none" {
                        Some(None)
                    } else {
                        ZeroBehavior::find(arg).map(Some)
                    };
                    match found {
                        Some(b) => {
                            self.started = true;
                            self.with_ctx(world, me, cache, rng, |ctx, tree, name| {
                                Self::set_behavior(ctx, tree, name, b)
                            });
                            reply(&mut out, format!("Behavior set to '{arg}'."));
                        }
                        None => reply(
                            &mut out,
                            format!("Failed to find behavior '{arg}'. PM !behaviors to see the full list."),
                        ),
                    }
                }
                Command::SetFreq => {
                    let args = tokenize(arg, ' ');
                    let freq = (args.len() == 1)
                        .then(|| atoi(args[0]))
                        .filter(|f| (0..=9999).contains(f));
                    match freq {
                        Some(f) => self.bot.requested_freq = Some(f as u16),
                        None => reply(&mut out, "Usage: !setfreq [freq]".into()),
                    }
                }
                Command::SetShip => {
                    if sender.is_empty() {
                        continue;
                    }
                    let args = tokenize(arg, ' ');
                    // Owner (2026-12-03): 9 is the Nightwasp, S spectates
                    // (zero: 9 spectated).
                    let usage = "Usage: !setship [shipNum 1-9|S|previous]".to_string();
                    if args.len() != 1 {
                        reply(&mut out, usage);
                        continue;
                    }
                    let value = args[0].chars().next().unwrap_or(' ');
                    let new_ship = if value == 'p' || value == 'P' {
                        match self.bb.value::<i32>("previous_ship") {
                            Some(s) => s,
                            None => continue,
                        }
                    } else if value == 's' || value == 'S' {
                        crate::zero::behavior::SPECTATOR as i32
                    } else if let Some(d) = value.to_digit(10).filter(|d| (1..=9).contains(d)) {
                        d as i32 - 1
                    } else {
                        reply(&mut out, usage);
                        continue;
                    };
                    // `SetPreviousShip`, then the new "request_ship".
                    let previous = self.bb.value::<i32>("request_ship").or_else(|| {
                        world.players.get(me as usize).map(|p| {
                            if p.spectating {
                                crate::zero::behavior::SPECTATOR as i32
                            } else {
                                p.kind.index() as i32
                            }
                        })
                    });
                    if let Some(prev) = previous {
                        self.bb.set("previous_ship", prev);
                    }
                    self.bb.set("request_ship", new_ship);
                }
                Command::Info => {
                    if sender.is_empty() {
                        continue;
                    }
                    let Some(p) = world.players.get(me as usize) else {
                        continue;
                    };
                    let pos = crate::zero::steering::to_tiles(p.ship.x, p.ship.y);
                    let mx = (pos.x / (1024.0 / 20.0)).floor() as u32;
                    let my = (pos.y / (1024.0 / 20.0)).floor() as u32 + 1;
                    let letter = (b'A' + mx as u8) as char;
                    reply(
                        &mut out,
                        format!(
                            "Location: 'TrenchWars:{arena_name}' {letter}{my} ({}, {})",
                            pos.x as u32, pos.y as u32
                        ),
                    );
                    reply(&mut out, format!("Behavior: {}", self.current_behavior()));
                }
                Command::Say => {
                    let filters = ["?password", "?passwd", "?squad"];
                    if filters.iter().any(|f| arg.contains(f)) {
                        reply(&mut out, "Message filtered.".into());
                        continue;
                    }
                    if let Some(rest) = arg.strip_prefix(':') {
                        if let Some(end) = rest.find(':') {
                            out.replies.push(Reply::Private {
                                to: rest[..end].to_string(),
                                text: rest[end + 1..].to_string(),
                            });
                            continue;
                        }
                    }
                    out.replies.push(Reply::Public(arg.to_string()));
                }
                Command::Quit => out.quit = true,
                Command::Reload => reply(
                    &mut out,
                    "Failed to reload config: Unknown file path.".into(),
                ),
                Command::Lock => {
                    let mut v = !self.bb.value_or("CmdLock", false);
                    match arg.chars().next() {
                        Some('t') | Some('T') => v = true,
                        Some('f') | Some('F') => v = false,
                        _ => {}
                    }
                    self.bb.set("CmdLock", v);
                    reply(
                        &mut out,
                        format!("Bot commands {}", if v { "locked" } else { "unlocked" }),
                    );
                }
            }
        }
        out
    }

    /// `GetCurrentBehaviorName`.
    pub fn current_behavior(&self) -> String {
        if self.behavior_name.is_empty() {
            "none".into()
        } else {
            self.behavior_name.clone()
        }
    }
}

/// C's `atoi`: leading digits (with a sign), 0 if none.
fn atoi(s: &str) -> i64 {
    let s = s.trim_start();
    let (neg, digits) = match s.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, s.strip_prefix('+').unwrap_or(s)),
    };
    let n: i64 = digits
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .fold(0i64, |a, c| {
            a.saturating_mul(10).saturating_add(c as i64 - '0' as i64)
        });
    if neg {
        -n
    } else {
        n
    }
}

/// Map knowledge shared by every bot in an arena: reach and a path finder
/// per ship radius, built when first needed.
#[derive(Default)]
pub struct MapCache {
    entries: Vec<(i64, Reach, Pathfinder)>,
    /// The flag room, worked out once (`None` inside: the map has none).
    flag_room: Option<Option<FlagRoom>>,
    /// Path searches done this tick (the runner resets it each tick).
    /// zero has no such limit and neither do its paths here; kept for the
    /// counters tests and the runner reset.
    pub searches: u32,
    /// zero's path graphs, one per ship radius (pixels), and the search
    /// scratch they share.
    zero: Vec<(i64, ZGraph, Option<Arc<TrenchWars>>)>,
    search: Option<Box<ZSearch>>,
    /// The arena's `DoorMode`, for Trench Wars' flag room (set by
    /// [`MapCache::zero_tw`]).
    door_mode: i16,
}

impl MapCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// The map's Trench Wars flag room, if it has one.
    pub fn flag_room(&mut self, map: &TileMap) -> Option<&FlagRoom> {
        self.flag_room
            .get_or_insert_with(|| crate::sector::flag_room(map))
            .as_ref()
    }

    /// zero's path graph for ships of `radius_px` pixels (built when first
    /// asked for), with the search scratch, doors brought up to date.
    pub fn zero_graph(&mut self, map: &TileMap, radius_px: i64) -> (&mut ZGraph, &mut ZSearch) {
        let i = self.zero_index(map, radius_px);
        let graph = &mut self.zero[i].1;
        graph.sync_doors(ZMap::new(map));
        let search = self.search.get_or_insert_with(Default::default);
        (graph, search)
    }

    /// Index of the graph for `radius_px`, built (with the Trench Wars
    /// zone's picture of the map, as zero builds it on joining) if new.
    fn zero_index(&mut self, map: &TileMap, radius_px: i64) -> usize {
        if let Some(i) = self.zero.iter().position(|e| e.0 == radius_px) {
            return i;
        }
        let trace = std::env::var_os("SSR_PERF_PATH").is_some();
        let started = std::time::Instant::now();
        if trace {
            eprintln!("perf path graph_begin radius_px={radius_px}");
        }
        let z = ZMap::new(map);
        let mut graph = {
            let _work = crate::perf::WorkTimer::new(1, radius_px);
            ZGraph::build(z, radius_px as f32 / 16.0)
        };
        if trace {
            eprintln!(
                "perf path graph_done radius_px={radius_px} ms={:.3}",
                started.elapsed().as_secs_f64() * 1000.0
            );
        }
        let search = self.search.get_or_insert_with(Default::default);
        if trace {
            eprintln!("perf path trench_begin radius_px={radius_px}");
        }
        let tw = {
            let _work = crate::perf::WorkTimer::new(2, radius_px);
            TrenchWars::build(map, &mut graph, search, self.door_mode).map(Arc::new)
        };
        if trace {
            eprintln!(
                "perf path trench_done radius_px={radius_px} total_ms={:.3}",
                started.elapsed().as_secs_f64() * 1000.0
            );
        }
        self.zero.push((radius_px, graph, tw));
        self.zero.len() - 1
    }

    /// zero's Trench Wars picture of the map for ships of `radius_px`
    /// (`None`: the map hasn't Trench Wars' 1 or 3 flags).
    pub fn zero_tw(
        &mut self,
        world: &sim::world::World,
        radius_px: i64,
    ) -> Option<Arc<TrenchWars>> {
        self.door_mode = world.arena.door_mode;
        let i = self.zero_index(&world.map, radius_px);
        self.zero[i].2.clone()
    }

    /// Reach and path finder for ships of `radius_px` pixels.
    pub fn for_radius(&mut self, map: &TileMap, radius_px: i64) -> (&Reach, &mut Pathfinder) {
        let i = match self.entries.iter().position(|e| e.0 == radius_px) {
            Some(i) => i,
            None => {
                let _work = crate::perf::WorkTimer::new(3, radius_px);
                self.entries.push((
                    radius_px,
                    Reach::build(map, radius_px),
                    Pathfinder::new(radius_px),
                ));
                self.entries.len() - 1
            }
        };
        let e = &mut self.entries[i];
        (&e.1, &mut e.2)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skill::Skill;
    use crate::tree::{leaf, Ctx, Status};
    use sim::settings::ShipKind;
    use sim::ship::Input;
    use sim::world::World;

    fn repel_on_tick_5(c: &mut Ctx) -> Status {
        if c.world.tick == 5 {
            c.bb.wish.press.repel = true;
        }
        Status::Success
    }

    fn always_fire(c: &mut Ctx) -> Status {
        c.bb.wish.fire_bullet = true;
        Status::Success
    }

    fn world() -> World {
        let mut w = World::new(TileMap::empty());
        w.add_player(ShipKind::Warbird, 0);
        w.step(&[Input::NONE]);
        w
    }

    #[test]
    fn bots_replan_when_doors_change() {
        // A wall of doors across the map. Reach counts doors as passable
        // (built once); routes follow the doors as they are now.
        let mut map = sim::map::TileMap::empty();
        for y in 0..1024 {
            map.set(520, y, 162);
        }
        let mut cache = MapCache::new();
        let (left, right) = ((500, 500), (540, 500));
        let (reach, finder) = cache.for_radius(&map, 14);
        assert!(reach.connected(left, right));
        assert_eq!(finder.find(&map, reach, left, right), None, "doors shut");
        map.doors_closed = 0; // all open: no rebuild needed
        let (reach, finder) = cache.for_radius(&map, 14);
        assert!(finder.find(&map, reach, left, right).is_some());
        map.doors_closed = 0b10; // only type 1 shut: type 0 is open
        let (reach, finder) = cache.for_radius(&map, 14);
        assert!(finder.find(&map, reach, left, right).is_some());
    }

    #[test]
    fn press_lasts_one_tick() {
        let mut w = world();
        let mut b = Brain::with_tree(leaf(repel_on_tick_5), Skill::Normal, 1);
        let mut cache = MapCache::new();
        while w.tick < 7 {
            let i = b.think(&w, 0, &mut cache);
            assert_eq!(i.repel, w.tick == 5, "tick {}", w.tick);
            w.step(&[i]);
        }
    }

    #[test]
    fn dead_bot_thinks_nothing() {
        let mut w = world();
        let mut b = Brain::with_tree(leaf(always_fire), Skill::Normal, 1);
        let mut cache = MapCache::new();
        assert!(b.think(&w, 0, &mut cache).bullet);
        w.players[0].enter_delay = 50;
        assert_eq!(b.think(&w, 0, &mut cache), Input::NONE);
        w.players[0].enter_delay = 0;
        w.remove_player(0);
        assert_eq!(b.think(&w, 0, &mut cache), Input::NONE);
        assert_eq!(b.think(&w, 9, &mut cache), Input::NONE);
    }

    #[test]
    fn timers_count_down() {
        let w = world();
        let mut b = Brain::with_tree(leaf(always_fire), Skill::Normal, 1);
        b.bb.set_timer(crate::tree::Timer::Defense, 3);
        let mut cache = MapCache::new();
        b.think(&w, 0, &mut cache);
        assert_eq!(b.bb.timer(crate::tree::Timer::Defense), 2);
    }
}
