//! A small behaviour-tree engine, in the style of zero's (MIT): each bot
//! runs a tree of checks and actions every tick.

use crate::brain::MapCache;
use crate::skill::Skill;
use crate::steer::Wish;
use sim::rng::VieRng;
use sim::world::World;

/// How a node did this tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Success,
    Failure,
    /// Still working on it (counts as "not done" for sequences and
    /// selectors alike).
    Running,
}

/// The bot's timers (ticks left; 0 = expired).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Timer {
    Reaction,
    Defense,
    Replan,
    Roam,
    Dodge,
    Spare1,
    Spare2,
    Spare3,
    /// Between attaching and detaching (zero's `attach_cooldown`).
    Attach,
    /// Between repels (zero's `defense_timer`), basing bots.
    Repel,
    /// Hurt and staying off (Team versus).
    FallBack,
}

/// A bot's memory between ticks.
#[derive(Clone, Debug, Default)]
pub struct Blackboard {
    /// Player being fought.
    pub target: Option<u16>,
    /// A player seen but not yet reacted to, and the tick first seen.
    pub noticed: Option<(u16, u32)>,
    /// Tick the target was last seen.
    pub target_seen_tick: u32,
    /// Route searches of this bot are rationed ([`crate::nodes::path_to`]):
    /// King of the Hill's, and when it may search again.
    pub thrifty: bool,
    pub next_search: u32,
    /// Where to aim (position units).
    pub aim: Option<(i64, i64)>,
    /// A place to go (position units); the turret's post.
    pub goal: Option<(i64, i64)>,
    /// The way being followed (tiles), and the tile it leads to.
    pub path: Vec<(u16, u16)>,
    pub path_goal: Option<(u16, u16)>,
    /// Tick the path was planned.
    pub path_tick: u32,
    /// What the bot wants to do this tick.
    pub wish: Wish,
    /// Ticks left on each [`Timer`].
    pub timers: [u32; 11],
    /// Damage that may hit us soon (1/1000 energy points).
    pub incoming: u32,
    /// Toggle states the bot last asked for (to press only on change).
    pub want_multifire: Option<bool>,
    pub want_antiwarp: Option<bool>,
    /// Where a dodge is heading, while dodging.
    pub dodge_to: Option<(i64, i64)>,
    /// Where roaming is heading.
    pub roam_to: Option<(i64, i64)>,
    /// The current aiming mistake (rotation units), changed now and then.
    pub aim_err: i64,
    /// The ship was alive last tick (a respawn resets places and toggles).
    pub was_alive: bool,
    /// zero's path following (current path, stuck counters).
    pub mover: crate::zero::movement::Mover,
    /// Rushing a low-energy enemy (zero's `rushing`): shoot whatever our
    /// energy.
    pub rushing: bool,
}

impl Blackboard {
    /// Forget player `id` (it left; its slot may soon hold someone else).
    pub fn forget(&mut self, id: u16) {
        if self.target == Some(id) {
            self.target = None;
            self.aim = None;
        }
        if matches!(self.noticed, Some((n, _)) if n == id) {
            self.noticed = None;
        }
    }
}

impl Blackboard {
    pub fn timer(&self, t: Timer) -> u32 {
        self.timers[t as usize]
    }
    pub fn set_timer(&mut self, t: Timer, ticks: u32) {
        self.timers[t as usize] = ticks;
    }
}

/// Everything a node may look at or change while it runs.
pub struct Ctx<'a> {
    pub world: &'a World,
    pub me: u16,
    pub bb: &'a mut Blackboard,
    pub rng: &'a mut VieRng,
    pub skill: Skill,
    pub cache: &'a mut MapCache,
}

/// A node of a behaviour tree.
pub enum Node {
    /// Runs children in order until one doesn't succeed.
    Sequence(Vec<Node>),
    /// Runs children in order until one doesn't fail.
    Selector(Vec<Node>),
    /// Runs every child: Success if any succeeded, else Running if any is
    /// running, else Failure.
    Parallel(Vec<Node>),
    /// Swaps Success and Failure.
    Invert(Box<Node>),
    /// Turns Failure into Success.
    Succeed(Box<Node>),
    /// A check or action.
    Leaf(fn(&mut Ctx) -> Status),
}

impl Node {
    pub fn run(&self, ctx: &mut Ctx) -> Status {
        match self {
            Node::Sequence(v) => {
                for n in v {
                    let s = n.run(ctx);
                    if s != Status::Success {
                        return s;
                    }
                }
                Status::Success
            }
            Node::Selector(v) => {
                for n in v {
                    let s = n.run(ctx);
                    if s != Status::Failure {
                        return s;
                    }
                }
                Status::Failure
            }
            Node::Parallel(v) => {
                let mut any_ok = false;
                let mut any_running = false;
                for n in v {
                    match n.run(ctx) {
                        Status::Success => any_ok = true,
                        Status::Running => any_running = true,
                        Status::Failure => {}
                    }
                }
                if any_ok {
                    Status::Success
                } else if any_running {
                    Status::Running
                } else {
                    Status::Failure
                }
            }
            Node::Invert(n) => match n.run(ctx) {
                Status::Success => Status::Failure,
                Status::Failure => Status::Success,
                Status::Running => Status::Running,
            },
            Node::Succeed(n) => match n.run(ctx) {
                Status::Failure => Status::Success,
                s => s,
            },
            Node::Leaf(f) => f(ctx),
        }
    }
}

pub fn seq(v: Vec<Node>) -> Node {
    Node::Sequence(v)
}
pub fn sel(v: Vec<Node>) -> Node {
    Node::Selector(v)
}
pub fn par(v: Vec<Node>) -> Node {
    Node::Parallel(v)
}
pub fn not(n: Node) -> Node {
    Node::Invert(Box::new(n))
}
pub fn ok(n: Node) -> Node {
    Node::Succeed(Box::new(n))
}
pub fn leaf(f: fn(&mut Ctx) -> Status) -> Node {
    Node::Leaf(f)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brain::MapCache;
    use crate::skill::Skill;
    use sim::map::TileMap;
    use sim::rng::VieRng;
    use sim::world::World;

    fn yes(c: &mut Ctx) -> Status {
        c.bb.timers[0] += 1;
        Status::Success
    }
    fn no(c: &mut Ctx) -> Status {
        c.bb.timers[1] += 1;
        Status::Failure
    }
    fn wait(c: &mut Ctx) -> Status {
        c.bb.timers[2] += 1;
        Status::Running
    }

    fn run(node: &Node) -> (Status, [u32; 3]) {
        let world = World::new(TileMap::empty());
        let mut bb = Blackboard::default();
        let mut rng = VieRng::new(1);
        let mut cache = MapCache::new();
        let mut ctx = Ctx {
            world: &world,
            me: 0,
            bb: &mut bb,
            rng: &mut rng,
            skill: Skill::Normal,
            cache: &mut cache,
        };
        let s = node.run(&mut ctx);
        (s, [bb.timers[0], bb.timers[1], bb.timers[2]])
    }

    #[test]
    fn sequence_stops_at_first_failure() {
        let (s, calls) = run(&seq(vec![leaf(yes), leaf(no), leaf(yes)]));
        assert_eq!(s, Status::Failure);
        assert_eq!(calls, [1, 1, 0]);
        let (s, calls) = run(&seq(vec![leaf(yes), leaf(wait), leaf(yes)]));
        assert_eq!(s, Status::Running);
        assert_eq!(calls, [1, 0, 1]);
        assert_eq!(run(&seq(vec![leaf(yes), leaf(yes)])).0, Status::Success);
    }

    #[test]
    fn selector_stops_at_first_success() {
        let (s, calls) = run(&sel(vec![leaf(no), leaf(yes), leaf(no)]));
        assert_eq!(s, Status::Success);
        assert_eq!(calls, [1, 1, 0]);
        assert_eq!(run(&sel(vec![leaf(no), leaf(no)])).0, Status::Failure);
        assert_eq!(
            run(&sel(vec![leaf(no), leaf(wait), leaf(yes)])).1,
            [0, 1, 1]
        );
    }

    #[test]
    fn parallel_runs_every_child() {
        let (s, calls) = run(&par(vec![leaf(no), leaf(yes), leaf(no)]));
        assert_eq!(s, Status::Success);
        assert_eq!(calls, [1, 2, 0]);
        assert_eq!(run(&par(vec![leaf(no), leaf(wait)])).0, Status::Running);
        assert_eq!(run(&par(vec![leaf(no), leaf(no)])).0, Status::Failure);
    }

    #[test]
    fn invert_and_succeed() {
        assert_eq!(run(&not(leaf(yes))).0, Status::Failure);
        assert_eq!(run(&not(leaf(no))).0, Status::Success);
        assert_eq!(run(&not(leaf(wait))).0, Status::Running);
        assert_eq!(run(&ok(leaf(no))).0, Status::Success);
        assert_eq!(run(&ok(leaf(wait))).0, Status::Running);
    }
}
