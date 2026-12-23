//! How Warzone bots fight (owner, 2026-12-22: "systems for attacking and
//! defending properly need major work"). Aiming, line of sight and firing
//! are Base Duel's own nodes; what is Warzone's is whom to fight, how far
//! from the post, and when to go and look for an enemy.

use crate::baseduel::combat::{BouncingShotNode, InSightNode, ShootEnemyNode};
use crate::baseduel::{Shared, State, NERF_KEY, ROLE_KEY, ROLE_RUSHER};
use crate::brain::MapCache;
use crate::skill::Skill;
use crate::warzone_nav::steer::{MMe, MSteer, Override};
use crate::warzone_nav::{rays, tactics};
use crate::warzone_team::Role;
use crate::zero::behavior::{BehaviorNode, Blackboard, BotController, ExecuteContext};
use crate::zero::map::ZMap;
use crate::zero::math::{normalize, v2, Vector2f};
use crate::zero::steering::{to_tiles, to_tiles_per_second};
use sim::flaggame::FlagState;
use sim::rng::VieRng;
use sim::ship::Input;
use sim::world::World;
use std::cell::RefCell;
use std::rc::Rc;

/// Gap kept from the enemy in a base (Base Duel rushers') and in the open.
const HOVER_BASE: f32 = 7.0;
const HOVER_OPEN: f32 = 10.0;
/// Below this share of full energy a pilot backs off to this gap while it
/// recovers, still facing the enemy.
const HURT: f32 = 0.25;
const HOVER_HURT: f32 = 22.0;
/// Too little energy to spend on a distant shot.
const SPENT: f32 = 0.12;
/// Carriers waiting to drop their flags stay this near the spot, and nearer
/// when the flags are about to drop (ticks).
const CARRIER_LEASH: f32 = 8.0;
const CARRIER_LAST: f32 = 3.0;
const DROP_SOON: u32 = 300;
/// The flag room's own guard and the other defenders.
const GUARD_LEASH: f32 = 20.0;
const DEFENDER_LEASH: f32 = 30.0;
/// Defenders look for enemies this near their post even unseen.
const HUNT: f32 = 45.0;
/// Pilots holding a line in the corridor.
const LINE_LEASH: f32 = 25.0;
const LINE_HUNT: f32 = 15.0;
/// Close enough to its post to be on duty; further off it is travelling.
const ON_DUTY: f32 = 40.0;

/// How a role fights.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stance {
    /// Take on enemies in sight within this many tiles (0: never stop for
    /// one, only fire at what is lined up).
    pub engage: f32,
    pub hover: f32,
    /// Stay within this distance of this spot.
    pub leash: Option<(Vector2f, f32)>,
    /// Go after unseen enemies this near the leash's spot.
    pub hunt: f32,
    /// The one to fight whenever he is in sight.
    pub quarry: Option<u16>,
}

fn centre((x, y): (i64, i64)) -> Vector2f {
    v2(x as f32 + 0.5, y as f32 + 0.5)
}

/// The stance for `role`. `guard`: the post is the flag room itself.
pub fn stance(world: &World, me: u16, role: Role, at: Vector2f) -> Stance {
    let travelling = Stance {
        engage: 0.0,
        hover: HOVER_OPEN,
        leash: None,
        hunt: 0.0,
        quarry: None,
    };
    let ship = &world.players[me as usize].ship;
    match role {
        Role::Deposit(room) => {
            let spot = centre(room);
            if at.distance(spot) > 12.0 {
                return travelling;
            }
            let last = ship.flag_timer > 0 && ship.flag_timer < DROP_SOON;
            Stance {
                engage: 45.0,
                hover: HOVER_BASE,
                leash: Some((spot, if last { CARRIER_LAST } else { CARRIER_LEASH })),
                ..travelling
            }
        }
        Role::Defend(post) => {
            let spot = centre(post);
            if at.distance(spot) > ON_DUTY {
                // On the way back: fight attackers met in the corridors.
                return Stance {
                    engage: 30.0,
                    hover: HOVER_BASE,
                    ..travelling
                };
            }
            let guard = flags_near(world, spot);
            Stance {
                engage: 50.0,
                hover: HOVER_BASE,
                leash: Some((spot, if guard { GUARD_LEASH } else { DEFENDER_LEASH })),
                hunt: if guard { GUARD_LEASH } else { HUNT },
                quarry: None,
            }
        }
        Role::Line(post) => {
            let spot = centre(post);
            if at.distance(spot) > ON_DUTY {
                return Stance {
                    engage: 30.0,
                    hover: HOVER_BASE,
                    ..travelling
                };
            }
            // The corridor may pass close by the next one: nobody is hunted
            // through a wall.
            Stance {
                engage: 50.0,
                hover: HOVER_BASE,
                leash: Some((spot, LINE_LEASH)),
                hunt: LINE_HUNT,
                quarry: None,
            }
        }
        // Back first; only what is right on top of him is fought.
        Role::FallBack(_) => Stance {
            engage: 8.0,
            hover: HOVER_BASE,
            ..travelling
        },
        Role::Attach(_) => Stance {
            engage: 30.0,
            ..travelling
        },
        Role::Stage(post) => Stance {
            engage: 30.0,
            leash: Some((centre(post), DEFENDER_LEASH)),
            ..travelling
        },
        Role::Assault(..) => Stance {
            engage: 45.0,
            hover: HOVER_BASE,
            ..travelling
        },
        // Anchors keep their distance (the navigator's job) and fight what
        // gets close.
        Role::Anchor(..) => Stance {
            engage: 20.0,
            hover: 20.0,
            ..travelling
        },
        Role::Ride(_) => Stance {
            engage: 35.0,
            ..travelling
        },
        Role::AssaultMouth(..) | Role::Attack(..) | Role::Reinforce(..) | Role::Rejoin(..) => {
            Stance {
                engage: 30.0,
                ..travelling
            }
        }
        Role::Intercept(id) => Stance {
            engage: 25.0,
            quarry: Some(id),
            ..travelling
        },
        Role::Escort(id) => {
            let friend = world.players.get(id as usize);
            Stance {
                engage: 35.0,
                leash: friend.map(|q| (to_tiles(q.ship.x, q.ship.y), 25.0)),
                ..travelling
            }
        }
        Role::Collect(..) => Stance {
            engage: 12.0,
            ..travelling
        },
        _ => travelling,
    }
}

/// Flags lie within a few tiles of `spot`.
fn flags_near(world: &World, spot: Vector2f) -> bool {
    world.flag_game.flags.iter().any(
        |f| matches!(*f, FlagState::OnMap { x, y, .. } if centre((x, y)).distance(spot) <= 12.0),
    )
}

/// What the fighter wants this tick.
#[derive(Clone, Copy, Debug, Default)]
pub struct Fight {
    /// Movement keys to use in place of the navigator's.
    pub movement: Option<Input>,
    /// Go here (an unseen enemy) in place of the role's destination.
    pub chase: Option<Vector2f>,
    pub bullet: bool,
    pub bomb: bool,
}

/// One bot's fighting memory.
pub struct Fighter {
    state: Shared,
    bb: Blackboard,
    bot: BotController,
}

impl Default for Fighter {
    fn default() -> Self {
        let mut bb = Blackboard::default();
        bb.set(ROLE_KEY, ROLE_RUSHER);
        Self {
            state: Rc::new(RefCell::new(State::default())),
            bb,
            bot: BotController::default(),
        }
    }
}

impl Fighter {
    /// The enemy worth fighting: near, in sight, carrying flags, or the one
    /// already being fought; `(id, where, in sight)`.
    fn choose(
        &self,
        world: &World,
        me: u16,
        m: &MMe,
        st: &Stance,
    ) -> Option<(u16, Vector2f, bool)> {
        let map = ZMap::new(&world.map);
        let mine = world.players[me as usize].frequency;
        let current = self.state.borrow().target;
        let mut best: Option<(f32, u16, Vector2f, bool)> = None;
        for q in &world.players {
            if q.left || !q.in_game || q.spectating || q.is_dead() || q.frequency == mine {
                continue;
            }
            let at = to_tiles(q.ship.x, q.ship.y);
            if world
                .map
                .is_safe_tile(world.map.get(at.x as i64, at.y as i64))
            {
                continue;
            }
            let d = at.distance(m.position);
            let quarry = st.quarry == Some(q.id);
            let reach = if quarry { 45.0 } else { st.engage.max(30.0) };
            // Not one that would draw us off our post.
            let off_post = st
                .leash
                .is_some_and(|(spot, leash)| at.distance(spot) > leash + 25.0);
            let seen = d <= reach && !off_post && !rays::radius_hit(map, m.position, at, 0.5);
            let hunted = st
                .leash
                .is_some_and(|(spot, _)| at.distance(spot) <= st.hunt);
            if !seen && !hunted {
                continue;
            }
            let mut cost = d;
            if !seen {
                cost += 40.0;
            }
            if q.ship.flags > 0 {
                cost -= 12.0;
            }
            if quarry {
                cost -= 15.0;
            }
            if current == Some(q.id) {
                cost -= 6.0;
            }
            if best.is_none_or(|(c, ..)| cost < c) {
                best = Some((cost, q.id, at, seen));
            }
        }
        best.map(|(_, id, at, seen)| (id, at, seen))
    }

    pub fn think(
        &mut self,
        world: &World,
        me: u16,
        cache: &mut MapCache,
        rng: &mut VieRng,
        skill: Skill,
        role: Role,
    ) -> Fight {
        let mut out = Fight::default();
        let p = &world.players[me as usize];
        let Some(m) = MMe::read(world, me) else {
            return out;
        };
        let st = stance(world, me, role, m.position);
        let choice = self.choose(world, me, &m, &st);
        self.state.borrow_mut().target = choice.map(|c| c.0);
        let Some((id, at, seen)) = choice else {
            return out;
        };
        let energy = p.ship.energy as f32 / p.ship.max_energy.max(1) as f32;
        // Aim and fire, as Base Duel does.
        self.bb.set(NERF_KEY, skill == Skill::Easy);
        self.bot.input = Input::NONE;
        {
            let mut ctx = ExecuteContext {
                bb: &mut self.bb,
                world,
                me,
                bot: &mut self.bot,
                cache,
                tw: None,
                duel: None,
                rng,
                dt: 0.01,
            };
            InSightNode(self.state.clone()).execute(&mut ctx);
            if seen {
                ShootEnemyNode(self.state.clone()).execute(&mut ctx);
            } else if p.ship.capability & sim::ship::flags::BOUNCING_BULLETS != 0 {
                BouncingShotNode(self.state.clone()).execute(&mut ctx);
            }
        }
        if energy > SPENT || at.distance(m.position) < 8.0 {
            out.bullet = self.bot.input.bullet;
            out.bomb = self.bot.input.bomb;
        }
        let quarry = st.quarry == Some(id);
        if seen && (quarry || m.position.distance(at) <= st.engage) {
            let aim = self.state.borrow().solution;
            if p.attached_to.is_some() {
                // A turret: turn on the spot, nothing else.
                let mut turn = MSteer::default();
                turn.face(&m, aim);
                out.movement = Some(turn.steer(&m, 1.0 / 60.0, Override::None));
                return out;
            }
            out.movement = Some(engage(
                world,
                me,
                &m,
                &st,
                at,
                aim,
                energy,
                &world.players[id as usize],
            ));
        } else if !seen {
            out.chase = Some(at);
        }
        out
    }
}

/// Movement keys to fight the enemy at `at`: hold the stance's gap from him
/// (inside the leash), nose on the aim point.
#[allow(clippy::too_many_arguments)]
fn engage(
    world: &World,
    me: u16,
    m: &MMe,
    st: &Stance,
    at: Vector2f,
    aim: Vector2f,
    energy: f32,
    enemy: &sim::player::Player,
) -> Input {
    let map = ZMap::new(&world.map);
    let hurt = energy < HURT;
    let hover = if hurt { HOVER_HURT } else { st.hover };
    let from_enemy = normalize(m.position - at);
    let mut spot = at + from_enemy * hover;
    let mut held = false;
    if let Some((post, leash)) = st.leash {
        let out = spot - post;
        if out.length() > leash {
            spot = post + normalize(out) * leash;
            held = true;
        }
    }
    // Only fly where there is nothing in the way.
    if rays::diameter_hit(map, m.position, spot, m.radius) {
        spot = if held || hurt {
            tactics::retreat_point(map, m, at)
                .filter(|&p| hurt && st.leash.is_none_or(|(post, l)| p.distance(post) <= l))
                .unwrap_or(m.position)
        } else {
            m.position
        };
        held = true;
    }
    let follow = if held {
        v2(0.0, 0.0)
    } else {
        to_tiles_per_second(enemy.ship.vx, enemy.ship.vy)
    };
    let mut steer = MSteer::default();
    steer.arrive(m, spot, follow);
    if m.velocity.length() > 0.5 {
        steer.avoid_walls(m, map, 35.0);
    }
    tactics::keep_apart(world, me, m, &mut steer);
    steer.face(m, aim);
    let mut keys = steer.steer(m, 1.0 / 60.0, Override::None);
    keys.afterburner = tactics::afterburner_wanted(
        keys.forward || keys.backward,
        energy,
        at.distance(m.position),
        false,
    );
    keys
}

#[cfg(test)]
mod tests {
    use crate::behaviours::Behaviour;
    use crate::brain::{Brain, MapCache};
    use crate::skill::Skill;
    use crate::warzone_nav::testkit::{place, world};
    use crate::warzone_team::Role;
    use sim::settings::ShipKind::*;
    use sim::ship::Input;
    use sim::world::World;
    use sim::UNITS_PER_TILE;

    /// Shots fired, and tiles from `post` at the furthest.
    #[derive(Debug, Default)]
    struct Seen {
        shots: u32,
        hits: u32,
        furthest: i64,
        killed: bool,
    }

    /// Player 0 flown by a Warzone bot with `role`, everyone else idle.
    fn run(w: &mut World, role: Role, post: (i64, i64), ticks: u32) -> Seen {
        let mut brain = Brain::new(Behaviour::WarzoneFlagging, Skill::Normal, 5);
        let mut cache = MapCache::new();
        let mut seen = Seen::default();
        for _ in 0..ticks {
            cache.searches = 0;
            let mut keys = vec![Input::NONE; w.players.len()];
            keys[0] = brain.think_warzone(w, 0, &mut cache, Some(role));
            // Hold the world while a route is worked out, so a busy machine
            // doesn't change the fight.
            for _ in 0..20_000 {
                if !brain.warzone_waiting() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(1));
                keys[0] = brain.think_warzone(w, 0, &mut cache, Some(role));
            }
            let before: Vec<_> = w.players.iter().map(|p| p.ship.energy).collect();
            let shots = w.weapons.list.iter().filter(|x| x.owner == 0).count();
            w.step(&keys);
            if w.weapons.list.iter().filter(|x| x.owner == 0).count() > shots {
                seen.shots += 1;
            }
            for (p, &e) in w.players.iter().zip(&before).skip(1) {
                seen.hits += u32::from(p.ship.energy < e);
                seen.killed |= p.is_dead();
            }
            let s = &w.players[0].ship;
            let at = (s.x / UNITS_PER_TILE, s.y / UNITS_PER_TILE);
            seen.furthest = seen
                .furthest
                .max((at.0 - post.0).abs().max((at.1 - post.1).abs()));
            if seen.killed {
                break;
            }
        }
        seen
    }

    #[test]
    fn a_carrier_waiting_on_the_flags_fights_back() {
        // Owner, 2026-12-22: "one of them sat still on the flags and never
        // fired".
        let post = (118, 111);
        let mut w = world(&[(Warbird, 0, post), (Warbird, 1, (138, 112))]);
        w.players[0].ship.flags = 2;
        w.players[0].ship.flag_timer = 20_000;
        w.players[0].ship.rotation = 30_000; // facing away
        let seen = run(&mut w, Role::Deposit(post), post, 1500);
        assert!(seen.killed, "{seen:?}");
        assert!(seen.furthest <= 10, "stays by the flags: {seen:?}");
    }

    #[test]
    fn a_guard_kills_an_enemy_in_the_room() {
        // "even when the enemy attackers were in the flagroom, they barely
        // actually attacked."
        for (k, &(ex, ey)) in [(136, 112), (108, 112), (126, 110)].iter().enumerate() {
            let post = (118, 111);
            let mut w = world(&[(Spider, 0, post), (Warbird, 1, (ex, ey))]);
            let seen = run(&mut w, Role::Defend(post), post, 1500);
            assert!(seen.killed, "enemy {k}: {seen:?}");
        }
    }

    #[test]
    fn a_defender_hunts_an_enemy_round_the_corner() {
        let post = (130, 111);
        let mut w = world(&[(Warbird, 0, post), (Warbird, 1, (149, 128))]);
        let seen = run(&mut w, Role::Defend(post), post, 3000);
        assert!(seen.killed, "{seen:?}");
    }

    #[test]
    fn a_defender_is_not_lured_away() {
        let post = (108, 111);
        let mut w = world(&[(Warbird, 0, post), (Warbird, 1, (149, 146))]);
        let seen = run(&mut w, Role::Defend(post), post, 1500);
        assert!(seen.furthest <= 32, "{seen:?}");
    }

    #[test]
    fn an_attacker_fights_the_defenders_he_meets() {
        let mut w = world(&[(Warbird, 0, (106, 111)), (Spider, 1, (130, 112))]);
        let seen = run(
            &mut w,
            Role::Assault((148, 146), (106, 111)),
            (106, 111),
            2000,
        );
        assert!(seen.killed, "{seen:?}");
    }

    #[test]
    fn a_pilot_on_his_way_fights_off_an_enemy() {
        let mut w = world(&[(Warbird, 0, (300, 300)), (Warbird, 1, (318, 304))]);
        place(&mut w, 1, (318, 304));
        let seen = run(
            &mut w,
            Role::AssaultMouth((400, 300), (420, 300)),
            (300, 300),
            1500,
        );
        assert!(seen.killed, "{seen:?}");
    }

    #[test]
    fn a_pilot_on_his_post_keeps_still_and_watches() {
        // Owner: guards "spin around" while they wait.
        let mut w = world(&[(Warbird, 0, (130, 111)), (Warbird, 1, (512, 512))]);
        let mut brain = Brain::new(Behaviour::WarzoneFlagging, Skill::Normal, 5);
        brain.warzone_watch = Some(crate::zero::math::v2(112.5, 111.5));
        let mut cache = MapCache::new();
        let (mut turned, mut last) = (0, 0);
        for t in 0..2500 {
            cache.searches = 0;
            let mut keys = vec![Input::NONE; 2];
            keys[0] = brain.think_warzone(&w, 0, &mut cache, Some(Role::Line((134, 111))));
            w.step(&keys);
            let r = w.players[0].ship.rotation;
            if t > 1000 {
                turned += (r - last)
                    .abs()
                    .min(sim::ROTATION_FULL_TURN - (r - last).abs());
            }
            last = r;
        }
        let s = &w.players[0].ship;
        let off = (s.x / UNITS_PER_TILE - 134)
            .abs()
            .max((s.y / UNITS_PER_TILE - 111).abs());
        assert!(off <= 4, "{off} tiles off");
        let turns = turned as f64 / sim::ROTATION_FULL_TURN as f64;
        assert!(turns < 2.0, "{turns:.1} full turns in 15 s");
    }
}
