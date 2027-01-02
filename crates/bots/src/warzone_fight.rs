//! How Warzone bots fight (owner, 2026-12-22: "systems for attacking and
//! defending properly need major work"; 2026-12-23: "a lot more decision
//! making for shooting and bombing"): whom to fight, how far from him and
//! from the post, how to move meanwhile, and what to do about a sniper.
//! Aiming is `warzone_aim`'s, dodging `warzone_dodge`'s.

use crate::skill::Skill;
use crate::warzone_aim::{towards, Aimer, Gun, Shot};
use crate::warzone_nav::steer::{MMe, MSteer, Override};
use crate::warzone_nav::{rays, tactics};
use crate::warzone_sense::Picture;
use crate::warzone_team::Role;
use crate::zero::map::ZMap;
use crate::zero::math::{normalize, v2, Vector2f};
use crate::zero::steering::{to_tiles, to_tiles_per_second};
use sim::flaggame::FlagState;
use sim::ship::Input;
use sim::world::World;

/// Gap kept from the enemy in a base (Base Duel rushers') and in the open.
const HOVER_BASE: f32 = 7.0;
const HOVER_OPEN: f32 = 10.0;
/// Below this share of full energy a pilot backs off to this gap while it
/// recovers, still facing the enemy.
const HURT: f32 = 0.25;
const HOVER_HURT: f32 = 22.0;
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

/// Enemies are looked at from this far (tiles): bombs reach that far.
const LOOK: f32 = 70.0;
/// An enemy this near (tiles) puts those on a post on their guard.
const ALERT: f32 = 75.0;
/// Firing angles are gone through this often (ticks).
const PLAN: u32 = 14;
/// Further off than this (tiles) a pilot stays side on between bombs, and
/// turns back to fire this long before the next is ready (ticks).
const SIDE_ON: f32 = 20.0;
const TURN_BACK: u32 = 55;
/// Being shelled without an answer for this long (ticks) calls for
/// something else: cover, or going after him.
const ENOUGH: u32 = 150;
/// Going after him lasts this long, and not again for so long (ticks).
const SALLY: u32 = 350;
const SALLY_REST: u32 = 900;

/// What the fighter wants this tick.
#[derive(Clone, Copy, Debug, Default)]
pub struct Fight {
    /// Movement keys to use in place of the navigator's.
    pub movement: Option<Input>,
    /// Go here (an unseen enemy) in place of the role's destination.
    pub chase: Option<Vector2f>,
    pub bullet: bool,
    pub bomb: bool,
    pub thor: bool,
    /// Where the nose should point.
    pub face: Option<Vector2f>,
    /// Stay near this spot (tiles).
    pub leash: Option<(Vector2f, f32)>,
    /// The enemy being fought, in sight.
    pub enemy: Option<u16>,
}

/// One bot's fighting memory.
#[derive(Default)]
pub struct Fighter {
    target: Option<u16>,
    /// The best angle found, and when.
    plan: Option<Shot>,
    planned: Option<u32>,
    /// Under fire without an answer since.
    pinned: Option<u32>,
    /// Out after a sniper until; not again before.
    sally: Option<(u16, u32)>,
    rested: u32,
    /// Out of his sight here, until.
    cover: Option<(Vector2f, u32)>,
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
        picture: &Picture,
    ) -> Option<(u16, Vector2f, bool)> {
        let map = ZMap::new(&world.map);
        let mine = world.players[me as usize].frequency;
        let current = self.target;
        let mut best: Option<(f32, u16, Vector2f, bool)> = None;
        for q in &world.players {
            if q.left || !q.in_game || q.spectating || q.is_dead() || q.frequency == mine {
                continue;
            }
            if !picture.sight.sees(mine, q.id) {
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
            let sniper = picture.shelled_by(me, 300) == Some(q.id);
            let reach = if st.leash.is_some() || sniper || quarry {
                LOOK
            } else {
                st.engage.max(30.0)
            };
            let seen = d <= reach && !rays::radius_hit(map, m.position, at, 0.5);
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
            // Together on one, the weakest first, and on whoever hurts us.
            cost -= 5.0 * picture.others_on(me, q.id).min(2) as f32;
            cost -= 12.0 * (1.0 - q.ship.energy as f32 / q.ship.max_energy.max(1) as f32);
            if sniper {
                cost -= 8.0;
            }
            if best.is_none_or(|(c, ..)| cost < c) {
                best = Some((cost, q.id, at, seen));
            }
        }
        best.map(|(_, id, at, seen)| (id, at, seen))
    }

    /// Fighting with the whole picture: who, from where, with what.
    pub fn think(
        &mut self,
        world: &World,
        me: u16,
        skill: Skill,
        role: Role,
        picture: &Picture,
    ) -> Fight {
        let Some(m) = MMe::read(world, me) else {
            return Fight::default();
        };
        let m = &m;
        let st = stance(world, me, role, m.position);
        let tick = world.tick;
        let until = |t: u32| (t.wrapping_sub(tick) as i32) > 0;
        let p = &world.players[me as usize];
        let map = ZMap::new(&world.map);
        let mut out = Fight {
            leash: st.leash,
            ..Fight::default()
        };
        let energy = p.ship.energy as f32 / p.ship.max_energy.max(1) as f32;
        let choice = self.choose(world, me, m, &st, picture);
        self.target = choice.map(|c| c.0);
        let seen = choice.filter(|c| c.2);
        out.enemy = seen.map(|c| c.0);

        // Guns.
        let aimer = Aimer::new(world, picture, me);
        if aimer.anyone() {
            if let Some(shot) = aimer.now() {
                match shot.gun {
                    Gun::Bullet => out.bullet = true,
                    Gun::Bomb => out.bomb = true,
                    Gun::Thor => out.thor = true,
                }
            }
            let every = if skill == Skill::Easy { 3 * PLAN } else { PLAN };
            let due = self
                .planned
                .is_none_or(|t| tick.wrapping_sub(t) >= every + u32::from(me) % 5);
            if due {
                self.planned = Some(tick);
                let soon = |cooldown: u32| cooldown <= 40;
                let bomb = (soon(p.ship.bomb_cooldown) && energy > 0.35)
                    .then(|| aimer.best(Gun::Bomb))
                    .flatten();
                // Guns only where the lead alone won't do: round corners.
                let bounce = p.ship.capability & sim::ship::flags::BOUNCING_BULLETS != 0;
                let bullet = (seen.is_none() && bounce)
                    .then(|| aimer.best(Gun::Bullet))
                    .flatten();
                let thor = (p.ship.thors > 0)
                    .then(|| aimer.best(Gun::Thor))
                    .flatten()
                    .filter(|s| s.score > 0.5);
                self.plan = [bomb, bullet, thor]
                    .into_iter()
                    .flatten()
                    .max_by(|a, b| a.score.total_cmp(&b.score));
            }
        } else {
            self.plan = None;
        }
        let planned = self.plan.map(|s| towards(m.position, s.direction));

        // Under fire from somebody we can't get at?
        let sniper = picture.shelled_by(me, 250);
        match sniper {
            Some(id) if seen.is_none_or(|c| c.0 != id) && self.plan.is_none() => {
                self.pinned.get_or_insert(tick);
            }
            _ => self.pinned = None,
        }

        if let Some((id, at, _)) = seen {
            let enemy = &world.players[id as usize];
            let speed = world.ships[p.kind.index()].weapons.bullet_speed as f32 / 160.0;
            let lead = crate::baseduel::shooter::calculate_shot(
                m.position,
                at,
                m.velocity,
                to_tiles_per_second(enemy.ship.vx, enemy.ship.vy),
                speed,
            )
            .unwrap_or(at);
            let gap = at.distance(m.position);
            // A bomb worth turning for, else the guns.
            let reach = speed * world.arena.weapons.bullet_alive_time as f32 / 100.0;
            let aim = match planned {
                Some(at)
                    if p.ship.bomb_cooldown <= 25
                        && energy > 0.5
                        && (gap > 14.0 || gap > reach) =>
                {
                    at
                }
                // Far off and nothing to fire yet: side on, so that thrust
                // takes us out of his line and not along it.
                _ if gap > SIDE_ON && p.ship.bomb_cooldown > TURN_BACK => {
                    let side = crate::zero::math::perpendicular(normalize(at - m.position));
                    let side = if side.dot(m.heading) < 0.0 {
                        side * -1.0
                    } else {
                        side
                    };
                    m.position + side * 20.0
                }
                _ => lead,
            };
            out.face = Some(aim);
            let quarry = st.quarry == Some(id);
            let bound = st.leash.is_some() || sniper == Some(id);
            if quarry || gap <= st.engage || bound {
                if p.attached_to.is_some() {
                    out.movement = Some(turn_to(m, aim));
                    return out;
                }
                let st = Stance {
                    hover: press(world, me, m, st.hover, energy, enemy),
                    ..st
                };
                out.movement = engage(world, me, m, &st, at, aim, energy, enemy, weave(me, tick));
                // (`None`: no way to him from here; on along the route.)
                return out;
            }
        }
        // Nobody in sight.
        out.face = out.face.or(planned);
        if p.attached_to.is_some() {
            out.movement = out.face.map(|at| turn_to(m, at));
            return out;
        }
        if let Some((_, at, false)) = choice {
            // An unseen enemy near the post: look for him, unless there is a
            // good shot from here.
            if self.plan.is_none() {
                out.chase = Some(at);
                return out;
            }
        }
        let Some((post, leash)) = st.leash else {
            return out;
        };
        // Out after him, when we are strong enough and may leave.
        if let Some((id, end)) = self.sally {
            let q = &world.players[id as usize];
            if until(end)
                && crate::warzone_tree::alive(q)
                && energy > 0.4
                && picture.sight.sees(p.frequency, id)
            {
                out.chase = Some(to_tiles(q.ship.x, q.ship.y));
                out.leash = None;
                return out;
            }
            self.sally = None;
            self.rested = tick.wrapping_add(SALLY_REST);
        }
        let pinned = self
            .pinned
            .is_some_and(|since| tick.wrapping_sub(since) >= ENOUGH);
        if let (true, Some(id)) = (pinned, sniper) {
            self.pinned = None;
            let q = &world.players[id as usize];
            let at = to_tiles(q.ship.x, q.ship.y);
            let (ours, theirs) = tactics::local_strength(world, me, m.position);
            let free = p.ship.flags == 0
                && matches!(role, Role::Defend(_) | Role::Line(_) | Role::Stage(_));
            if free
                && picture.sight.sees(p.frequency, id)
                && crate::warzone_tree::alive(q)
                && !until(self.rested)
                && energy > 0.7
                && ours >= theirs
                && at.distance(m.position) < 60.0
            {
                self.sally = Some((id, tick.wrapping_add(SALLY)));
            } else {
                self.cover = cover(map, m, post, leash, at).map(|c| (c, tick.wrapping_add(500)));
            }
        }
        // On a post with enemies about: never a sitting target.
        let near_enemy = world.players.iter().any(|q| {
            crate::warzone_tree::alive(q)
                && q.frequency != p.frequency
                && picture
                    .sight
                    .last(p.frequency, q.id)
                    .is_some_and(|at| at.distance(m.position) <= ALERT)
        });
        if (near_enemy || sniper.is_some()) && m.position.distance(post) <= leash.max(6.0) {
            let centre = self.cover.filter(|c| until(c.1)).map_or(post, |c| c.0);
            let last = p.ship.flags > 0 && leash <= CARRIER_LAST;
            let spot = if last {
                post
            } else {
                sway(map, m, centre, me, tick)
            };
            let mut steer = MSteer::default();
            steer.arrive(m, spot, v2(0.0, 0.0));
            tactics::keep_apart(world, me, m, &mut steer);
            if let Some(at) = out.face {
                steer.face(m, at);
            }
            out.movement = Some(steer.steer(m, 1.0 / 60.0, Override::None));
        }
        out
    }
}

fn turn_to(m: &MMe, at: Vector2f) -> Input {
    let mut turn = MSteer::default();
    turn.face(m, at);
    turn.steer(m, 1.0 / 60.0, Override::None)
}

/// The gap to keep: nearer when he is weak and we are many, further when it
/// is the other way round (Base Duel's energy and team-threat balance).
fn press(
    world: &World,
    me: u16,
    m: &MMe,
    hover: f32,
    energy: f32,
    enemy: &sim::player::Player,
) -> f32 {
    let his = enemy.ship.energy as f32 / enemy.ship.max_energy.max(1) as f32;
    let (ours, theirs) = tactics::local_strength(world, me, m.position);
    let balance = (theirs - ours) / (theirs + ours).max(1.0);
    (hover + 12.0 * (his - energy) + 8.0 * balance).clamp(4.0, 26.0)
}

/// Side to side while fighting (tiles), each pilot to his own beat.
fn weave(me: u16, tick: u32) -> f32 {
    let beat = 90 + u32::from(me) * 13 % 50;
    let k = (tick + u32::from(me) * 37) / beat;
    // Not a plain back and forth: that can be led.
    let mix = (k ^ (u32::from(me) << 3)).wrapping_mul(2_654_435_761) >> 28;
    let far = 1.5 + mix as f32 / 8.0;
    if k.is_multiple_of(2) {
        far
    } else {
        -far
    }
}

/// A new spot round `centre` every second or so, with a clear way to it.
fn sway(map: ZMap, m: &MMe, centre: Vector2f, me: u16, tick: u32) -> Vector2f {
    let beat = 80 + u32::from(me) * 11 % 40;
    let k = (tick + u32::from(me) * 29) / beat;
    let mix = (k.wrapping_mul(31) ^ u32::from(me)).wrapping_mul(2_654_435_761);
    let first = mix >> 29;
    let far = 2.0 + (mix >> 20 & 7) as f32 * 0.35;
    // The far side of the last one first, then round.
    for i in 0..8u32 {
        let dir = (first + k % 2 * 4 + i * 3) % 8;
        let a = dir as f32 / 8.0 * std::f32::consts::TAU;
        for d in [far, 1.5] {
            let at = centre + v2(a.sin(), -a.cos()) * d;
            if !rays::diameter_hit(map, centre, at, m.radius + 0.1)
                && !rays::diameter_hit(map, m.position, at, m.radius)
            {
                return at;
            }
        }
    }
    centre
}

/// A spot near the post out of the sight of `from`, with a clear way there.
fn cover(map: ZMap, m: &MMe, post: Vector2f, leash: f32, from: Vector2f) -> Option<Vector2f> {
    let reach = leash.min(14.0);
    let mut best: Option<(f32, Vector2f)> = None;
    for ring in 1..=(reach / 2.0) as i32 {
        for k in 0..12 {
            let a = k as f32 / 12.0 * std::f32::consts::TAU;
            let at = post + v2(a.sin(), -a.cos()) * (ring as f32 * 2.0);
            if rays::diameter_hit(map, m.position, at, m.radius)
                || !rays::diameter_hit(map, from, at, m.radius)
            {
                continue;
            }
            let d = at.distance(m.position) + at.distance(post) * 0.5;
            if best.is_none_or(|b| d < b.0) {
                best = Some((d, at));
            }
        }
    }
    best.map(|b| b.1)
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
    side: f32,
) -> Option<Input> {
    let map = ZMap::new(&world.map);
    let hurt = energy < HURT;
    let hover = if hurt { HOVER_HURT } else { st.hover };
    let from_enemy = normalize(m.position - at);
    let mut spot = at + from_enemy * hover;
    if side != 0.0 {
        let aside = spot + crate::zero::math::perpendicular(from_enemy) * side;
        if !rays::diameter_hit(map, m.position, aside, m.radius) {
            spot = aside;
        }
    }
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
        // Seen through a gap no ship fits: a whole team of attackers sat
        // and turned at the mouth for a minute.
        if st.leash.is_none() && !hurt && at.distance(m.position) > 10.0 {
            return None;
        }
        spot = if held || hurt {
            tactics::retreat_point(map, m, at)
                .filter(|&p| hurt && st.leash.is_none_or(|(post, l)| p.distance(post) <= l))
                .unwrap_or(m.position)
        } else {
            m.position
        };
        held = true;
    }
    if side != 0.0 && spot.distance(m.position) < 1.5 {
        // Nowhere better to be: still not a sitting target.
        let centre = st
            .leash
            .filter(|(post, leash)| m.position.distance(*post) > leash * 0.4)
            .map_or(m.position, |l| l.0);
        spot = sway(map, m, centre, me, world.tick);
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
        // (Flickering on the spot with it on burnt half his energy.)
        (keys.forward || keys.backward) && spot.distance(m.position) > 6.0,
        energy,
        at.distance(m.position),
        false,
    );
    Some(keys)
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

    /// Bombed from `far` tiles away for 20 s: bombs in answer, tiles moved.
    fn shelled_guard(far: i64) -> (usize, i64) {
        let post = (146, 111);
        let mut w = world(&[(Warbird, 0, post), (Warbird, 1, (146 - far, 111))]);
        for p in &mut w.players {
            p.ship.bombs = 1;
        }
        w.arena.weapons.bomb_damage_level = 900_000;
        for s in &mut w.ships {
            s.weapons.bomb_speed = 4000;
        }
        let mut brain = Brain::new(Behaviour::WarzoneFlagging, Skill::Normal, 5);
        let mut cache = MapCache::new();
        let (mut bombs, mut moved, mut last) = (0, 0, w.players[0].ship.x);
        for t in 0..2000u32 {
            let mut keys = vec![Input::NONE; 2];
            keys[0] = brain.think_warzone(&w, 0, &mut cache, Some(Role::Line(post)));
            w.players[1].ship.rotation = 10_000;
            for p in &mut w.players {
                p.ship.energy = p.ship.max_energy;
            }
            keys[1].bomb = t % 200 == 0;
            w.step(&keys);
            bombs += w
                .events
                .iter()
                .filter(|e| {
                    matches!(e, sim::world::Event::Fired { player: 0, kind } if kind.bomb().is_some())
                })
                .count();
            let x = w.players[0].ship.x;
            moved += (x - last).abs();
            last = x;
        }
        (bombs, moved / UNITS_PER_TILE)
    }

    #[test]
    fn a_guard_shelled_from_afar_moves_and_answers() {
        // Owner: an entrance guard "just sat at a corner and let me bomb
        // them from a distance without moving or firing anything". (From one
        // distance alone it is luck how often he comes to shoot.)
        let guards: Vec<_> = (35..47).map(shelled_guard).collect();
        let bombs: usize = guards.iter().map(|g| g.0).sum();
        assert!(bombs >= 4 * guards.len(), "{guards:?}");
        assert!(guards.iter().all(|g| g.1 > 10), "{guards:?}");
    }
}
