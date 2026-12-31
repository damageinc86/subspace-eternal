//! One bot's brain: its tree, its memory and its dice.

use crate::behaviours::Behaviour;
use crate::path::Pathfinder;
use crate::reach::Reach;
use crate::sector::FlagRoom;
use crate::skill::Skill;
use crate::steer::{steer, Wish};
use crate::tree::{Blackboard, Ctx, Node};
use crate::warzone_nav::steer::{MMe, MSteer, Override};
use crate::warzone_team::Role;
use crate::zero::map::{fu16, ZMap};
use crate::zero::path::{find_path, Graph as ZGraph, Path as ZPath, Search as ZSearch};
use crate::zero::steering::Me;
use crate::zero::trench::TrenchWars;
use sim::map::TileMap;
use sim::rng::VieRng;
use sim::ship::Input;
use sim::world::World;
use std::sync::Arc;

/// Slow enough to call it standing still (tiles a second).
const STILL: f32 = 0.35;

/// Keys to stop (nose or tail against the drift, whichever is nearer), and
/// then to face `watch`.
fn hold_still(m: &MMe, watch: Option<crate::zero::math::Vector2f>) -> Input {
    let speed = m.velocity.length();
    if speed <= STILL {
        return watch.map_or(Input::NONE, |at| {
            let mut turn = MSteer::default();
            turn.face(m, at);
            Input {
                forward: false,
                backward: false,
                ..turn.steer(m, 1.0 / 60.0, Override::None)
            }
        });
    }
    let drift = m.velocity * (1.0 / speed);
    let along = m.heading.dot(drift);
    let nose = if along < 0.0 { drift * -1.0 } else { drift };
    let mut turn = MSteer::default();
    turn.face(m, m.position + nose * 10.0);
    let aligned = along.abs() > 0.97;
    Input {
        forward: aligned && along < 0.0,
        backward: aligned && along >= 0.0,
        ..turn.steer(m, 1.0 / 60.0, Override::None)
    }
}

/// One bot's brain.
pub struct Brain {
    pub behaviour: Option<Behaviour>,
    /// zero's own basing bot (Trench Wars base behaviours), when this is
    /// one.
    pub zero: Option<ZeroBrain>,
    /// A Base Duel bot's own brain, when this is one.
    pub duel: Option<crate::baseduel::brain::BaseDuelBrain>,
    pub skill: Skill,
    warzone_nav: crate::warzone_nav::Navigator,
    warzone_open: crate::warzone_nav::OpenNavigator,
    warzone_fight: crate::warzone_fight::Fighter,
    /// Where a Warzone pilot on his post looks.
    pub warzone_watch: Option<crate::zero::math::Vector2f>,
    warzone_dodge: crate::warzone_dodge::Dodger,
    /// What the team planner knows that matters to his gear.
    pub warzone_situation: crate::warzone_items::Situation,
    warzone_kit: crate::warzone_items::Kit,
    warzone_greens: crate::warzone_greens::Greener,
    /// The job he last logged.
    warzone_said: Option<Role>,
    /// The post he has come to rest on.
    warzone_rest: Option<(i64, i64)>,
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
        if let Some(role) = behaviour.base_duel_role() {
            b.duel = Some(crate::baseduel::brain::BaseDuelBrain::new(role, skill));
        }
        b
    }

    /// A brain running any tree (for tests and future custom behaviours).
    pub fn with_tree(tree: Node, skill: Skill, seed: i32) -> Self {
        Self {
            behaviour: None,
            zero: None,
            duel: None,
            warzone_nav: Default::default(),
            warzone_open: Default::default(),
            warzone_fight: Default::default(),
            warzone_watch: None,
            warzone_dodge: Default::default(),
            warzone_situation: Default::default(),
            warzone_kit: Default::default(),
            warzone_greens: Default::default(),
            warzone_said: None,
            warzone_rest: None,
            skill,
            tree,
            bb: Blackboard::default(),
            rng: VieRng::new(seed),
        }
    }

    /// A route search is still running (tests hold the world for it).
    #[cfg(test)]
    pub fn warzone_waiting(&self) -> bool {
        self.warzone_nav.waiting() || self.warzone_open.waiting()
    }

    /// Warzone objectives use the ordinary movement and weapon nodes, not
    /// the Base Duel or Trench Wars role-specific trees.
    pub fn think_warzone(
        &mut self,
        world: &World,
        me: u16,
        cache: &mut MapCache,
        role: Option<Role>,
    ) -> Input {
        // Taken out while in use: the pilot also needs the rest of the cache.
        let mut picture = std::mem::take(&mut cache.picture);
        picture.refresh(world);
        let (keys, fight) = self.warzone_keys(world, me, cache, role, &picture);
        let out = self.warzone_instincts(world, me, role, keys, &fight, &picture);
        match fight.enemy {
            Some(e) => picture.fighting.insert(me, e),
            None => picture.fighting.remove(&me),
        };
        cache.picture = picture;
        out
    }

    /// Whatever the pilot was going to do: not into a shot, and the right
    /// item at the right moment.
    fn warzone_instincts(
        &mut self,
        world: &World,
        me: u16,
        role: Option<Role>,
        want: Input,
        fight: &crate::warzone_fight::Fight,
        picture: &crate::warzone_sense::Picture,
    ) -> Input {
        let p = &world.players[me as usize];
        if p.left || !p.in_game || p.is_dead() || want.attach.is_some() {
            return want;
        }
        let react = match self.skill {
            Skill::Easy => 25,
            Skill::Normal => 6,
            _ => 3,
        };
        let way = self.warzone_dodge.choose(
            world,
            picture,
            me,
            want,
            crate::warzone_dodge::Wishes {
                leash: fight.leash.map(|(at, l)| ((at.x, at.y), l)),
                face: fight.face.map(|at| (at.x, at.y)),
                react,
            },
        );
        let mut keys = way.keys;
        crate::warzone_items::use_items(world, me, role, fight, &way, &mut keys);
        self.warzone_kit.use_gear(
            world,
            me,
            role,
            fight,
            picture,
            &self.warzone_situation,
            &mut keys,
        );
        keys
    }

    fn warzone_keys(
        &mut self,
        world: &World,
        me: u16,
        cache: &mut MapCache,
        role: Option<Role>,
        picture: &crate::warzone_sense::Picture,
    ) -> (Input, crate::warzone_fight::Fight) {
        use sim::UNITS_PER_TILE;
        let Some(p) = world.players.get(me as usize) else {
            return (Input::NONE, Default::default());
        };
        if p.left || !p.in_game || p.spectating || p.is_dead() {
            self.bb.was_alive = false;
            return (Input::NONE, Default::default());
        }
        if !self.bb.was_alive {
            self.warzone_nav = Default::default();
            self.warzone_open = Default::default();
            self.warzone_fight = Default::default();
            self.warzone_dodge = Default::default();
            self.bb = Blackboard::default();
            self.bb.was_alive = true;
        }
        if let Some(m) = Me::read(world, me) {
            self.bb.mover.observe(world, &m);
        }
        for timer in &mut self.bb.timers {
            *timer = timer.saturating_sub(1);
        }
        self.bb.wish = Wish::default();
        let c = Ctx {
            world,
            me,
            bb: &mut self.bb,
            rng: &mut self.rng,
            skill: self.skill,
            cache,
        };
        let attach_target = match role {
            Some(
                Role::Attach(target) | Role::Reinforce(target, _, _) | Role::Rejoin(target, _, _),
            ) => Some(target),
            _ => None,
        };
        if let Some(target) = attach_target {
            if p.attached_to.is_none()
                && world.turrets_of(me).is_empty()
                && world.players.get(target as usize).is_some_and(|q| {
                    q.in_game
                        && !q.left
                        && !q.spectating
                        && !q.is_dead()
                        && q.frequency == p.frequency
                        && q.attached_to.is_none()
                        && world.turrets_of(target).len()
                            < world.ships[q.kind.index()].weapons.turret_limit as usize
                })
                && p.ship.energy >= p.ship.max_energy
                && p.ship.bounty >= world.ships[p.kind.index()].weapons.attach_bounty
                && world.tick % 50 == u32::from(me) % 50
            {
                return (
                    Input {
                        attach: Some(target),
                        ..Input::NONE
                    },
                    Default::default(),
                );
            }
        }
        if let Some(Role::Detach(target)) = role {
            if p.attached_to == Some(target) {
                return (
                    Input {
                        attach: Some(target),
                        ..Input::NONE
                    },
                    Default::default(),
                );
            }
        }
        let position = (p.ship.x, p.ship.y);
        let at_tile = |(x, y): (i64, i64)| {
            (
                x * UNITS_PER_TILE + UNITS_PER_TILE / 2,
                y * UNITS_PER_TILE + UNITS_PER_TILE / 2,
            )
        };
        let target = match role {
            Some(
                Role::Deposit(t)
                | Role::EnterBase(t)
                | Role::Defend(t)
                | Role::Line(t)
                | Role::FallBack(t)
                | Role::Stage(t)
                | Role::Collect(_, t)
                | Role::Attack(_, t)
                | Role::Anchor(t, _)
                | Role::Assault(t, _)
                | Role::AssaultMouth(t, _)
                | Role::Reinforce(_, t, _)
                | Role::Rejoin(_, _, t),
            ) => Some(at_tile(t)),
            Some(Role::Intercept(id) | Role::Escort(id)) => world
                .players
                .get(id as usize)
                .filter(|other| {
                    !other.left && other.in_game && !other.spectating && !other.is_dead()
                })
                .map(|other| {
                    let current = (other.ship.x, other.ship.y);
                    if other.frequency != p.frequency && !picture.sight.sees(p.frequency, other.id)
                    {
                        // Out of sight: to where he was seen last.
                        if let Some(at) = picture.sight.last(p.frequency, other.id) {
                            return (
                                (at.x * UNITS_PER_TILE as f32) as i64,
                                (at.y * UNITS_PER_TILE as f32) as i64,
                            );
                        }
                    }
                    if matches!(role, Some(Role::Intercept(_))) {
                        let limit = 1024 * UNITS_PER_TILE - 1;
                        let predicted = (
                            (current.0 + other.ship.vx * 100).clamp(0, limit),
                            (current.1 + other.ship.vy * 100).clamp(0, limit),
                        );
                        let px = |at: (i64, i64)| {
                            (at.0 / sim::UNITS_PER_PIXEL, at.1 / sim::UNITS_PER_PIXEL)
                        };
                        if crate::reach::ship_line_clear(
                            &world.map,
                            px(current),
                            px(predicted),
                            world.ships[p.kind.index()].radius_pixels(),
                        ) {
                            return predicted;
                        }
                    }
                    current
                }),
            _ => None,
        };
        // Inside the enemy flag room: the flags themselves.
        let target = match role {
            Some(Role::Assault(room, _)) => crate::warzone_live::takeable_flag(world, me, room)
                .map(at_tile)
                .or(target),
            _ => target,
        };
        // An enemy near enough to matter comes before the journey.
        let fight = role.map_or_else(Default::default, |role| {
            self.warzone_fight.think(world, me, c.skill, role, picture)
        });
        let mut fight = fight;
        if self.warzone_situation.sneak && p.ship.status & sim::ship::flags::CLOAK != 0 {
            // Past them, not at them.
            fight.movement = None;
            fight.chase = None;
        }
        let chasing = fight.chase.is_some();
        let target = fight.chase.map_or(target, |at| {
            Some((
                (at.x * UNITS_PER_TILE as f32) as i64,
                (at.y * UNITS_PER_TILE as f32) as i64,
            ))
        });
        // Nothing to fight: a mine to lay up the corridor, or greens to pick
        // up on the way.
        let errand = (fight.enemy.is_none() && !chasing && fight.movement.is_none())
            .then(|| {
                self.warzone_situation.mine_at.map(at_tile).or_else(|| {
                    self.warzone_greens.on_the_way(
                        world,
                        me,
                        role,
                        self.warzone_situation.green_up,
                        target,
                    )
                })
            })
            .flatten();
        let target = errand.or(target);
        // Riding: only turn and shoot.
        if matches!(role, Some(Role::Ride(_))) {
            let mut keys = fight.movement.unwrap_or(Input::NONE);
            keys.bullet = fight.bullet;
            keys.bomb = fight.bomb;
            keys.thor = fight.thor;
            return (keys, fight);
        }
        let mut interior_keys = fight.movement;
        if let (Some(goal), None) = (target, fight.movement) {
            let near = (position.0 - goal.0).abs().max((position.1 - goal.1).abs());
            let hold = !chasing
                && errand.is_none()
                && matches!(
                    role,
                    Some(Role::Deposit(_) | Role::Defend(_) | Role::Line(_) | Role::Stage(_))
                );
            if c.bb.goal != Some(goal) {
                let moved = c.bb.goal.is_none_or(|old| {
                    (old.0 - goal.0).abs().max((old.1 - goal.1).abs()) >= 3 * UNITS_PER_TILE
                });
                if moved && errand.is_none() && self.warzone_said != role {
                    self.warzone_said = role;
                    c.cache.events.push(format!(
                        "Warzone player {me}: new destination {role:?}, flags={}, timer={}",
                        p.ship.flags, p.ship.flag_timer
                    ));
                }
                c.bb.goal = Some(goal);
            }
            let entrance_approach = matches!(
                role,
                Some(Role::EnterBase(_) | Role::AssaultMouth(..) | Role::Reinforce(..))
            ) && near <= 24 * UNITS_PER_TILE;
            // On his post: stop, stay, and look where they will come from
            // (steering for the exact spot had them circle it, spinning).
            let guarding =
                !chasing && matches!(role, Some(Role::Defend(_) | Role::Line(_) | Role::Stage(_)));
            let reach = if self.warzone_rest == Some(goal) {
                8
            } else {
                3
            };
            let rest = guarding && errand.is_none() && near * 2 <= reach * UNITS_PER_TILE;
            self.warzone_rest = rest.then_some(goal);
            if rest {
                interior_keys = Some(
                    MMe::read(world, me)
                        .map_or(Input::NONE, |m| hold_still(&m, self.warzone_watch)),
                );
            } else if entrance_approach
                || chasing
                || matches!(
                    role,
                    Some(Role::Deposit(_) | Role::Assault(..) | Role::Anchor(..))
                )
                || (self.warzone_open.needs_corridors(world.tick) && near > UNITS_PER_TILE)
            {
                let destination = crate::zero::steering::to_tiles(goal.0, goal.1);
                interior_keys = if !matches!(role, Some(Role::Assault(..) | Role::Anchor(..))) {
                    self.warzone_nav
                        .travel(world, me, destination, &mut c.cache.warzone_nav)
                } else {
                    self.warzone_nav.assault(
                        world,
                        me,
                        destination,
                        &mut c.cache.warzone_nav,
                        matches!(role, Some(Role::Anchor(..))),
                    )
                };
                // Still looking for the way: don't sit, try the open route.
                if matches!(role, Some(Role::Intercept(_) | Role::Escort(_)))
                    && !entrance_approach
                    && self.warzone_nav.searching()
                {
                    if let Some(st) = self.warzone_open.travel(
                        world,
                        me,
                        destination,
                        &mut c.bb.mover,
                        &mut c.cache.warzone_nav,
                    ) {
                        interior_keys = None;
                        c.bb.wish.move_to = Some(goal);
                        c.bb.wish.path_steer = Some((st, goal));
                    }
                }
                if interior_keys.is_none() && world.tick % 200 == u32::from(me) % 200 {
                    c.cache.events.push(format!(
                        "Warzone player {me}: interior route unavailable: {}, flags={}, timer={}",
                        self.warzone_nav.diagnostic, p.ship.flags, p.ship.flag_timer
                    ));
                }
            } else if hold && near <= UNITS_PER_TILE / 2 {
                c.bb.goal = Some(goal);
                c.bb.wish.arrive = Some(goal);
            } else {
                if let Some(st) = self.warzone_open.travel(
                    world,
                    me,
                    crate::zero::steering::to_tiles(goal.0, goal.1),
                    &mut c.bb.mover,
                    &mut c.cache.warzone_nav,
                ) {
                    c.bb.wish.move_to = Some(goal);
                    c.bb.wish.path_steer = Some((st, goal));
                } else {
                    c.bb.wish.arrive = Some(position);
                }
            }
        }
        let me_now = Me::read(world, me);
        let mut keys = steer(&p.ship, me_now.as_ref(), &self.bb.wish);
        if let Some(interior) = interior_keys {
            keys.forward = interior.forward;
            keys.backward = interior.backward;
            keys.left = interior.left;
            keys.right = interior.right;
            keys.afterburner = interior.afterburner;
            keys.mine = interior.mine;
        }
        keys.bullet |= fight.bullet;
        keys.bomb |= fight.bomb;
        keys.thor |= fight.thor;
        if world.tick % 5 == u32::from(me) % 5 {
            crate::warzone_nav::tactics::combat_items(
                world,
                me,
                matches!(role, Some(Role::Anchor(..))),
                &mut keys,
            );
        }
        (keys, fight)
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
        if let Some(d) = self.duel.as_mut() {
            return d.think(world, me, cache, &mut self.rng);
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
        let keys = steer(&p.ship, me_now.as_ref(), &self.bb.wish);
        let match_on = cache.versus.as_ref().is_some_and(|v| v.playing);
        if self.behaviour == Some(Behaviour::VersusFighter) && match_on {
            return self.out_of_harm(world, me, cache, keys);
        }
        keys
    }

    /// Team versus pilots look where shots will go as the Warzone pilots
    /// do, and make another move if theirs would get them hit.
    fn out_of_harm(&mut self, world: &World, me: u16, cache: &mut MapCache, want: Input) -> Input {
        // (Taken out while in use, as for the Warzone pilots.)
        let mut picture = std::mem::take(&mut cache.picture);
        picture.refresh(world);
        let tile = |v: i64| v as f32 / sim::UNITS_PER_TILE as f32;
        let wishes = crate::warzone_dodge::Wishes {
            leash: None,
            face: self.bb.aim.map(|(x, y)| (tile(x), tile(y))),
            react: match self.skill {
                Skill::Easy => 25,
                Skill::Normal => 6,
                _ => 3,
            },
        };
        let way = (self.warzone_dodge).choose(world, &picture, me, want, wishes);
        cache.picture = picture;
        way.keys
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
        let duel = cache.duel;
        let mut ctx = crate::zero::behavior::ExecuteContext {
            bb: &mut self.bb,
            world,
            me,
            bot: &mut self.bot,
            cache,
            tw,
            duel,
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

/// How long a bot trusts its last answer to "my route to the base entrance /
/// flag" (ticks, 100 a second) before asking again. A found route is
/// rechecked quickly; "no route" (often doors shut across it) less often,
/// because proving there is none is the most expensive search there is.
const ROUTE_RECHECK_TICKS: u32 = 25;
const NO_ROUTE_RECHECK_TICKS: u32 = 100;
/// A bot that has moved more than this many tiles since its last answer
/// asks again (its distance along the route would otherwise be stale).
const ROUTE_RECHECK_MOVE_TILES: i32 = 4;
/// Route search work (nodes expanded) the throttled checks may spend per
/// tick, all bots together. One search that gives up costs 100,000 (about
/// 20 ms); 17 of them every tick froze the game in owner testing
/// (2026-12-08). Past the budget, bots keep their last answer a little
/// longer and take turns, so no tick pays for more than about one.
const ROUTE_WORK_PER_TICK: usize = 50_000;
/// The same for the ways of Team versus bots, about 2 ms.
const FAR_WORK_PER_TICK: usize = 10_000;
#[cfg(test)]
const MAX_ONE_SEARCH: usize = 100_000;

/// A bot's last answer to one throttled route question.
struct RouteMemo {
    tick: u32,
    from: (i32, i32),
    doors: u8,
    path: ZPath,
}

/// Map knowledge shared by every bot in an arena: reach and a path finder
/// per ship radius, built when first needed.
#[derive(Default)]
pub struct MapCache {
    /// Last answers to throttled route questions, by (bot, goal tile x,
    /// goal tile y, frequency). See [`MapCache::recent_route`].
    route_memo: std::collections::HashMap<(u16, u16, u16, u16), RouteMemo>,
    /// When the next thrifty bot may search a route ([`crate::nodes::path_to`]).
    pub next_search: u32,
    /// The tick `route_work` counts for, and the search work spent in it.
    route_tick: u32,
    route_work: usize,
    /// The most search work [`crate::nodes::path_to`] did in one tick, for
    /// tests: a tick has 10 ms, and 100,000 nodes take 20.
    pub most_work: usize,
    work_tick: (u32, usize),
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
    /// The Base Duel match this tick (set by [`crate::runner::Runner::set_duel`]).
    pub duel: Option<crate::duelview::DuelView>,
    /// The Team versus match (set by [`crate::runner::Runner::set_versus`]).
    pub versus: Option<crate::versus::VersusView>,
    /// Who asked for teammates to attach to him there.
    pub calls: crate::versus_attach::Calls,
    /// The King of the Hill round, while one is on (set by
    /// [`crate::runner::Runner::set_king`]).
    pub king: Option<crate::king::KingView>,
    /// Lines for the session log (drained into [`crate::runner::Runner::events`]).
    pub events: Vec<String>,
    /// Base Duel (Marvin) path graphs by ship radius (pixels), the search
    /// scratch they share, and base routes by (base, radius); `None`
    /// inside: no route (not tried again).
    warzone_nav: crate::warzone_nav::Cache,
    /// What the Warzone teams see and forecast, shared by their bots.
    pub picture: crate::warzone_sense::Picture,
    md_graphs: Vec<(i64, std::sync::Arc<crate::baseduel::graph::MGraph>)>,
    md_search: Option<Box<crate::baseduel::graph::MSearch>>,
    md_routes: std::collections::HashMap<
        (u32, i64),
        Option<std::sync::Arc<crate::baseduel::search::Route>>,
    >,
}

impl MapCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// zero's route from `from` to `to`, asked by bot `me` (a ship of
    /// `radius_px`) on tick `tick`, for questions that don't need a new answer
    /// every tick ("am I near the entrance?", "can I reach the flag?"). The
    /// bot's last answer is reused while it is recent, the doors haven't
    /// changed and the bot hasn't moved far; and once this tick's search
    /// budget is spent, every bot keeps its earlier answer (or, never having
    /// asked, gets "no route") until a later tick.
    #[allow(clippy::too_many_arguments)]
    pub fn recent_route(
        &mut self,
        map: &TileMap,
        tick: u32,
        me: u16,
        radius_px: i64,
        from: crate::zero::math::Vector2f,
        to: crate::zero::math::Vector2f,
        frequency: u16,
    ) -> ZPath {
        if self.route_tick != tick {
            self.route_tick = tick;
            self.route_work = 0;
        }
        let key = (me, fu16(to.x), fu16(to.y), frequency);
        let at = (from.x as i32, from.y as i32);
        if let Some(m) = self.route_memo.get(&key) {
            let age = tick.wrapping_sub(m.tick);
            let moved = (m.from.0 - at.0).abs().max((m.from.1 - at.1).abs());
            // Bots spread their rechecks over a few ticks.
            let interval = if m.path.is_empty() {
                NO_ROUTE_RECHECK_TICKS
            } else {
                ROUTE_RECHECK_TICKS
            } + me as u32 % 8;
            let recent =
                age < interval && moved <= ROUTE_RECHECK_MOVE_TILES && m.doors == map.doors_closed;
            if recent || self.route_work >= ROUTE_WORK_PER_TICK {
                return m.path.clone();
            }
        } else if self.route_work >= ROUTE_WORK_PER_TICK {
            // Never asked before and this tick's budget is spent: "no route"
            // for now; it asks on a later tick, in turn with the others.
            return ZPath::default();
        }
        let (graph, search) = self.zero_graph(map, radius_px);
        let path = find_path(graph, search, ZMap::new(map), from, to, frequency as u32);
        self.route_work += search.last_expansions();
        if self.route_memo.len() >= 1024 {
            self.route_memo.clear();
        }
        self.route_memo.insert(
            key,
            RouteMemo {
                tick,
                from: at,
                doors: map.doors_closed,
                path: path.clone(),
            },
        );
        path
    }

    /// Whether [`crate::nodes::path_to`] may still search this tick (Team
    /// versus; the bots take turns).
    pub(crate) fn may_search(&self, tick: u32) -> bool {
        self.work_tick.0 != tick || self.work_tick.1 < FAR_WORK_PER_TICK
    }

    /// Note what a search of [`crate::nodes::path_to`] cost.
    pub(crate) fn worked(&mut self, tick: u32, n: usize) {
        if self.work_tick.0 != tick {
            self.work_tick = (tick, 0);
        }
        self.work_tick.1 += n;
        self.most_work = self.most_work.max(self.work_tick.1);
    }

    /// The Base Duel (Marvin) path graph for ships of `radius_px`,
    /// built when first asked for (logged with its build time).
    pub fn md_graph(
        &mut self,
        map: &TileMap,
        radius_px: i64,
    ) -> std::sync::Arc<crate::baseduel::graph::MGraph> {
        if let Some((_, g)) = self.md_graphs.iter().find(|e| e.0 == radius_px) {
            return g.clone();
        }
        let started = std::time::Instant::now();
        let g = std::sync::Arc::new(crate::baseduel::graph::MGraph::build(
            ZMap::new(map),
            radius_px as f32 / 16.0,
        ));
        self.events.push(format!(
            "Base Duel path graph: radius {radius_px}: built in {:.0} ms",
            started.elapsed().as_secs_f64() * 1000.0
        ));
        self.md_graphs.push((radius_px, g.clone()));
        g
    }

    /// The search scratch for [`Self::md_graph`] graphs.
    pub fn md_search(&mut self) -> &mut crate::baseduel::graph::MSearch {
        self.md_search.get_or_insert_with(Default::default)
    }

    /// Base `base`'s route (Marvin `BasePaths`) from its freq 0 tile to
    /// its freq 1 tile (`tiles`) for ships of `radius_px`, built when first
    /// asked for; `None` when the base has none.
    pub fn md_route(
        &mut self,
        map: &TileMap,
        base: u32,
        tiles: [(i64, i64); 2],
        radius_px: i64,
    ) -> Option<std::sync::Arc<crate::baseduel::search::Route>> {
        use crate::zero::math::v2;
        let key = (base, radius_px);
        if !self.md_routes.contains_key(&key) {
            let g = self.md_graph(map, radius_px);
            let started = std::time::Instant::now();
            let centre = |(x, y): (i64, i64)| v2(x as f32 + 0.5, y as f32 + 0.5);
            let route = crate::baseduel::search::Route::build(
                &g,
                self.md_search(),
                ZMap::new(map),
                centre(tiles[0]),
                centre(tiles[1]),
            );
            let route = (!route.is_empty()).then(|| std::sync::Arc::new(route));
            self.events.push(match &route {
                Some(r) => format!(
                    "Base Duel route: base {base} radius {radius_px}: {:.0} tiles in {:.1} ms",
                    r.distance(0, r.points.len() - 1),
                    started.elapsed().as_secs_f64() * 1000.0
                ),
                None => format!("Base Duel route: base {base} radius {radius_px}: none"),
            });
            self.md_routes.insert(key, route);
        }
        self.md_routes.get(&key).cloned().flatten()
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

    /// An open map with the goal boxed in by doors: with the doors shut the
    /// regions still say "connected" (they count doors as open), so every
    /// search floods the map and gives up at the expansion limit — the
    /// owner's 2026-12-08 freeze log.
    fn shut_in_goal() -> (TileMap, crate::zero::math::Vector2f) {
        let mut map = TileMap::empty();
        for i in 500..=520 {
            for (x, y) in [(i, 500), (i, 520), (500, i), (520, i)] {
                map.set(x, y, 162);
            }
        }
        map.doors_closed = 0xFF;
        (map, crate::zero::math::v2(510.5, 510.5))
    }

    #[test]
    fn route_checks_share_a_per_tick_search_budget() {
        use crate::zero::math::v2;
        let (map, goal) = shut_in_goal();
        let mut cache = MapCache::new();
        // Twelve basing bots ask on the same tick: no more than the budget
        // plus the one search that crossed it is spent.
        for me in 0..12u16 {
            let from = v2(200.5 + me as f32 * 3.0, 200.5);
            assert!(cache
                .recent_route(&map, 1, me, 14, from, goal, 0)
                .is_empty());
        }
        assert!(
            cache.route_work >= MAX_ONE_SEARCH,
            "the first bot really searched"
        );
        assert!(cache.route_work < ROUTE_WORK_PER_TICK + MAX_ONE_SEARCH);
        // The same question again on the same tick costs nothing.
        cache.route_work = 0;
        let from = v2(200.5, 200.5);
        assert!(cache.recent_route(&map, 1, 0, 14, from, goal, 0).is_empty());
        assert_eq!(cache.route_work, 0);
        // Every bot gets a turn on later ticks: none waits forever.
        let mut asked = std::collections::HashSet::new();
        for tick in 200..240 {
            for me in 0..12u16 {
                let memo = |c: &MapCache| c.route_memo.get(&(me, 510, 510, 0)).map(|m| m.tick);
                let before = memo(&cache);
                let from = v2(200.5 + me as f32 * 3.0, 200.5);
                cache.recent_route(&map, tick, me, 14, from, goal, 0);
                if memo(&cache) != before {
                    asked.insert(me);
                }
            }
            assert!(cache.route_work < ROUTE_WORK_PER_TICK + MAX_ONE_SEARCH);
        }
        assert_eq!(asked.len(), 12);
    }

    #[test]
    fn route_checks_ask_again_when_doors_open_or_the_bot_moves() {
        use crate::zero::math::v2;
        let (mut map, goal) = shut_in_goal();
        let mut cache = MapCache::new();
        let from = v2(480.5, 510.5);
        assert!(cache.recent_route(&map, 1, 0, 14, from, goal, 0).is_empty());
        // Doors open on the next tick: the new answer is used at once.
        map.doors_closed = 0;
        let path = cache.recent_route(&map, 2, 0, 14, from, goal, 0);
        assert!(!path.is_empty(), "doors open");
        // Moving a few tiles keeps the answer; moving further asks again.
        cache.route_work = 0;
        cache.recent_route(&map, 3, 0, 14, v2(483.5, 510.5), goal, 0);
        assert_eq!(cache.route_work, 0);
        cache.route_tick = 4;
        cache.recent_route(&map, 4, 0, 14, v2(470.5, 510.5), goal, 0);
        assert!(cache.route_memo[&(0, 510, 510, 0)].from == (470, 510));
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
