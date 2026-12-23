//! Warzone team decisions that lean on the way through a base (owner,
//! 2026-12-22: like Base Duel, "very complex behavior trees for anchoring,
//! attaching, swinging, and rushing", and after a successful attack either
//! taking the base over or carrying the flags home). All pure: they read
//! the world and answer.

use crate::warzone_nav::steer::MMe;
use crate::warzone_nav::{rays, Survey};
use crate::warzone_team::Tile;
use crate::zero::map::ZMap;
use crate::zero::math::{v2, Vector2f};
use crate::zero::steering::to_tiles;
use sim::flaggame::FlagState;
use sim::player::Player;
use sim::world::World;

/// Attaching must save at least this much flying (tiles).
pub const WORTH_ATTACHING: f32 = 50.0;
/// Riders launch themselves at an enemy this near...
pub const LAUNCH_AT: f32 = 28.0;
/// ...once they have this share of energy back (attaching costs two
/// thirds), or at once when he is on top of them.
pub const LAUNCH_ENERGY: f32 = 0.5;
pub const LAUNCH_NOW: f32 = 12.0;
/// With nobody about they ride until recharged, or nearly there.
pub const RECHARGED: f32 = 0.9;
pub const ARRIVED: f32 = 18.0;
/// Flags one carrier gathers before he heads home (zero's and Marvin's
/// flag bots: three).
pub const ENOUGH_FLAGS: u16 = 3;
/// How far out of his way he goes for another.
pub const GATHER_RANGE: f32 = 45.0;

pub fn alive(p: &Player) -> bool {
    !p.left && p.in_game && !p.spectating && !p.is_dead()
}

pub fn position(p: &Player) -> Vector2f {
    to_tiles(p.ship.x, p.ship.y)
}

pub fn centre(t: Tile) -> Vector2f {
    v2(t.0 as f32 + 0.5, t.1 as f32 + 0.5)
}

fn energy(p: &Player) -> f32 {
    p.ship.energy as f32 / p.ship.max_energy.max(1) as f32
}

/// The nearest living enemy of `freq` in plain sight of `at`, and how far.
pub fn enemy_in_sight(world: &World, freq: u16, at: Vector2f, within: f32) -> Option<f32> {
    let map = ZMap::new(&world.map);
    world
        .players
        .iter()
        .filter(|q| alive(q) && q.frequency != freq)
        .map(position)
        .filter(|e| e.distance(at) <= within && !rays::diameter_hit(map, at, *e, 0.0))
        .map(|e| e.distance(at))
        .min_by(f32::total_cmp)
}

/// Whom pilot `id`, bound for `room`, should attach to: the free teammate
/// nearest the room along the corridor, when that saves a long flight.
/// `taken(id)`: seats already promised this time. `stop`: how far short of
/// the room (tiles of corridor) he is bound, 0 for the room itself.
pub fn lead_for(
    world: &World,
    survey: &Survey,
    room: Tile,
    stop: f32,
    id: u16,
    taken: &dyn Fn(u16) -> usize,
) -> Option<u16> {
    let me = &world.players[id as usize];
    if me.attached_to.is_some() || !world.turrets_of(id).is_empty() {
        return None;
    }
    let mine = (survey.to_go(room, position(me))? - stop).abs();
    world
        .players
        .iter()
        .filter(|q| {
            q.id != id && alive(q) && q.frequency == me.frequency && q.attached_to.is_none()
        })
        .filter(|q| {
            let seats = world.ships[q.kind.index()].weapons.turret_limit as usize;
            world.turrets_of(q.id).len() + taken(q.id) < seats
        })
        .filter(|q| {
            // In the base, or at its mouth with the others.
            survey.inside(room, position(q))
                || survey
                    .mouth(room)
                    .is_some_and(|m| m.distance(position(q)) <= RALLY_RANGE)
        })
        .filter_map(|q| {
            survey
                .to_go(room, position(q))
                .map(|d| ((d - stop).abs(), q))
        })
        .filter(|&(d, _)| d + WORTH_ATTACHING < mine)
        // One about to die is no way in, unless there is nobody else.
        .min_by(|(a, p), (b, q)| {
            let cost = |d: f32, p: &Player| if energy(p) < 0.2 { d + 500.0 } else { d };
            cost(*a, p).total_cmp(&cost(*b, q))
        })
        .map(|(_, q)| q.id)
}

/// How long (ticks) attackers wait at the enemy's mouth for each other.
pub const RALLY_TICKS: u32 = 1200;
/// This many together go in at once.
pub const RALLY_SIZE: usize = 3;
/// Round the mouth, this near (tiles), counts as there.
pub const RALLY_RANGE: f32 = 20.0;

/// Should the attackers (`team`, all bound for a base with this `mouth`)
/// hold at the mouth for each other? Not once anyone is inside, not for
/// ever (`waited` ticks), and not for one pilot alone.
pub fn rally(there: usize, team: usize, anyone_inside: bool, waited: u32) -> bool {
    !anyone_inside && there > 0 && there < team.min(RALLY_SIZE) && waited < RALLY_TICKS
}

/// With every flag ours, share the `free` pilots (id, where he is, the base
/// he guarded before) out over our bases, evenly with the guards each has.
/// Those already posted stay while their base isn't overfull.
pub fn guard_all(free: &[(u16, Tile, Option<Tile>)], bases: &[(Tile, usize)]) -> Vec<(u16, Tile)> {
    if bases.is_empty() {
        return Vec::new();
    }
    let total = free.len() + bases.iter().map(|b| b.1).sum::<usize>();
    let share = total.div_ceil(bases.len());
    let mut count: Vec<usize> = bases.iter().map(|b| b.1).collect();
    let mut out = Vec::new();
    let mut rest = Vec::new();
    for &(id, at, before) in free {
        match bases.iter().position(|b| Some(b.0) == before) {
            Some(i) if count[i] < share => {
                count[i] += 1;
                out.push((id, bases[i].0));
            }
            _ => rest.push((id, at)),
        }
    }
    let far = |a: Tile, b: Tile| (a.0 - b.0).abs() + (a.1 - b.1).abs();
    for (id, at) in rest {
        // The nearest base with room; the emptiest if none has.
        let i = (0..bases.len())
            .min_by_key(|&i| (count[i].saturating_sub(share - 1), far(at, bases[i].0)))
            .unwrap_or(0);
        count[i] += 1;
        out.push((id, bases[i].0));
    }
    out
}

/// Attackers regroup this far before the flag room (tiles of corridor)...
pub const REGROUP_AT: f32 = 60.0;
/// ...for up to this long, then rush it together for this long (ticks).
pub const REGROUP_TICKS: u32 = 1500;
pub const RUSH_TICKS: u32 = 2000;

/// Enough of us before the flag room to rush it? `ready` there, of `team`
/// attackers in all, against `defenders`. Going in one at a time only feeds
/// the defenders (one team held 7 of 8 flags for a whole match and never
/// took the last room).
pub fn rush(ready: usize, team: usize, defenders: usize, waited: u32) -> bool {
    ready > 0 && (ready >= team.min(defenders.max(2)) || waited >= REGROUP_TICKS)
}

/// A rider bound for `room`: stay on, or let go (his carrier's speed throws
/// him forward: "swinging")? `stop`: how far short of the room his own post
/// is, if he has one in the corridor.
pub fn keep_riding(world: &World, survey: &Survey, room: Tile, stop: Option<f32>, id: u16) -> bool {
    let me = &world.players[id as usize];
    let Some(carrier) = me.attached_to else {
        return false;
    };
    let lead = &world.players[carrier as usize];
    let at = position(lead);
    let left = survey
        .to_go(room, at)
        .unwrap_or_else(|| at.distance(centre(room)));
    if left <= ARRIVED {
        return false;
    }
    if let Some(stop) = stop.filter(|&s| left <= s + 10.0) {
        // Past his post, on somebody going further in: off, whatever the
        // energy (they rode on into the flag room). On somebody who holds
        // that post too he can recharge.
        let speed = lead.ship.vx.abs().max(lead.ship.vy.abs());
        if left < stop - 30.0 || speed > 600 {
            return false;
        }
    }
    match enemy_in_sight(world, me.frequency, at, LAUNCH_AT) {
        Some(d) if d <= LAUNCH_NOW => false,
        Some(_) => energy(me) < LAUNCH_ENERGY,
        None => energy(me) < RECHARGED,
    }
}

/// After taking flags in an enemy flag room: stay and hold it, or take them
/// home?
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Capture {
    /// Drop them here: the base is ours now, or the game is won with it.
    TakeOver,
    /// We still hold a base, and this one can't be held: go.
    CarryHome,
}

/// How many flags are `freq`'s, on the map or in hand.
pub fn flags_of(world: &World, freq: u16) -> usize {
    world
        .flag_game
        .flags
        .iter()
        .filter(|f| match **f {
            FlagState::OnMap { owner, .. } => owner == Some(freq),
            FlagState::Carried { player } => world
                .players
                .get(player as usize)
                .is_some_and(|p| p.frequency == freq),
        })
        .count()
}

/// Every flag is `freq`'s, on the map or in hand.
pub fn every_flag(world: &World, freq: u16) -> bool {
    let total = world.flag_game.flags.len();
    total > 0 && flags_of(world, freq) == total
}

/// With this little left (ticks) before their flags drop there is no time to
/// wait for each other.
pub const NO_TIME: u32 = 5000;

/// The enemies of `freq` have every flag and drop the last of them, and so
/// win, before long: go in now, with whoever is there.
pub fn last_chance(world: &World, freq: u16) -> bool {
    let timers = world
        .players
        .iter()
        .filter(|p| alive(p) && p.frequency != freq && p.ship.flags > 0)
        .map(|p| (p.frequency, p.ship.flag_timer));
    let mut latest: Option<(u16, u32)> = None;
    for (f, t) in timers {
        if latest.is_some_and(|l| l.0 != f) {
            return false;
        }
        latest = Some((f, latest.map_or(t, |l| l.1.max(t))));
    }
    latest.is_some_and(|(f, t)| t > 0 && t <= NO_TIME && every_flag(world, f))
}

/// Holding every flag, a team keeps two bases for this long at most (ticks).
pub const HOLD_TWO_BASES: u32 = 9000;

pub fn after_capture(world: &World, freq: u16, room: Tile, home: Option<Tile>) -> Capture {
    let r = centre(room);
    let near = |t: Tile, at: Vector2f| centre(t).distance(at) <= 45.0;
    let flags = &world.flag_game.flags;
    let all_ours = every_flag(world, freq);
    let held = home.filter(|&h| h != room).is_some_and(|h| {
        flags.iter().any(|f| match *f {
            FlagState::OnMap { x, y, owner } => owner == Some(freq) && near(h, centre((x, y))),
            FlagState::Carried { player } => {
                let p = &world.players[player as usize];
                alive(p) && p.frequency == freq && near(h, position(p))
            }
        })
    });
    if !held {
        return Capture::TakeOver;
    }
    // Every flag is ours, and dropping them wins. Soon: here. Otherwise
    // take them home, so that everybody has one base to hold, not two
    // (half a team lost one of them within the four minutes, each time).
    if all_ours {
        let wait = world
            .players
            .iter()
            .filter(|p| p.frequency == freq && p.ship.flags > 0)
            .map(|p| p.ship.flag_timer)
            .max()
            .unwrap_or(0);
        return if wait <= HOLD_TWO_BASES {
            Capture::TakeOver
        } else {
            Capture::CarryHome
        };
    }
    let count = |own: bool| {
        world
            .players
            .iter()
            .filter(|p| alive(p) && (p.frequency == freq) == own && position(p).distance(r) <= 45.0)
            .count()
    };
    // Two bases to hold: only with the upper hand here.
    if count(true) > count(false) + 1 {
        Capture::TakeOver
    } else {
        Capture::CarryHome
    }
}

/// Another flag worth picking up on the way home: loose (not in any of
/// `rooms`), near, not already `wanted`, and no enemy about.
pub fn another_flag(
    world: &World,
    id: u16,
    rooms: &[Tile],
    wanted: &dyn Fn(usize) -> bool,
) -> Option<(usize, Tile)> {
    let p = &world.players[id as usize];
    let limit = world.arena.flags.carry_limit().min(ENOUGH_FLAGS);
    if p.ship.flags == 0 || p.ship.flags >= limit {
        return None;
    }
    // Time to get home must be left on the drop timer.
    if p.ship.flag_timer > 0 && p.ship.flag_timer < 3000 {
        return None;
    }
    let at = MMe::read(world, id)?.position;
    if enemy_in_sight(world, p.frequency, at, 30.0).is_some() {
        return None;
    }
    world
        .flag_game
        .flags
        .iter()
        .enumerate()
        .filter_map(|(k, f)| match *f {
            FlagState::OnMap { x, y, owner } if owner != Some(p.frequency) => Some((k, (x, y))),
            _ => None,
        })
        .filter(|&(k, t)| {
            !wanted(k)
                && centre(t).distance(at) <= GATHER_RANGE
                && rooms.iter().all(|&r| centre(r).distance(centre(t)) > 40.0)
        })
        .min_by(|a, b| {
            centre(a.1)
                .distance(at)
                .total_cmp(&centre(b.1).distance(at))
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::warzone_nav::testkit::world;
    use sim::settings::ShipKind::*;

    const ROOM: Tile = (148, 146);
    const MOUTH: Tile = (106, 111);

    fn survey(w: &World) -> Survey {
        let mut s = Survey::default();
        for _ in 0..20_000 {
            s.learn(w, ROOM, MOUTH);
            if s.known(ROOM) {
                return s;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        panic!("the corridor was never surveyed");
    }

    #[test]
    fn distance_follows_the_corridor() {
        let w = world(&[]);
        let s = survey(&w);
        let end = s.to_go(ROOM, v2(148.5, 140.5)).unwrap();
        let bend = s.to_go(ROOM, v2(148.5, 112.0)).unwrap();
        let mouth = s.to_go(ROOM, v2(106.5, 111.5)).unwrap();
        assert!(
            end < 10.0 && bend > 25.0 && mouth > bend + 30.0,
            "{end} {bend} {mouth}"
        );
        // Outside: the way to the mouth on top.
        assert!(s.to_go(ROOM, v2(512.0, 512.0)).unwrap() > mouth + 400.0);
        assert!(s.inside(ROOM, v2(130.0, 111.5)));
        assert!(!s.inside(ROOM, v2(512.0, 512.0)));
    }

    #[test]
    fn defenders_hold_the_last_stretch() {
        // Not the mouth: on Redstar that is 800 tiles of corridor away.
        let w = world(&[]);
        let s = survey(&w);
        let choke = s.before(ROOM, 30.0).unwrap();
        let left = s
            .to_go(ROOM, v2(choke.0 as f32 + 0.5, choke.1 as f32 + 0.5))
            .unwrap();
        assert!((24.0..36.0).contains(&left), "{choke:?} {left}");
        // A short base: its mouth.
        assert_eq!(s.before(ROOM, 5000.0), Some(MOUTH));
    }

    #[test]
    fn far_pilots_attach_to_the_one_furthest_in() {
        let mut w = world(&[
            (Warbird, 0, (512, 512)),
            (Terrier, 0, (112, 111)),
            (Terrier, 0, (140, 111)),
            (Terrier, 1, (147, 130)),
        ]);
        for s in &mut w.ships {
            s.weapons.turret_limit = 2;
        }
        let s = survey(&w);
        assert_eq!(lead_for(&w, &s, ROOM, 0.0, 0, &|_| 0), Some(2));
        // His seats are promised: the next one.
        let full = |id| if id == 2 { 2 } else { 0 };
        assert_eq!(lead_for(&w, &s, ROOM, 0.0, 0, &full), Some(1));
        // Nearly as far in himself: no.
        assert_eq!(lead_for(&w, &s, ROOM, 0.0, 1, &|_| 0), None);
    }

    #[test]
    fn riders_recharge_then_launch() {
        let mut w = world(&[
            (Warbird, 0, (115, 111)),
            (Terrier, 0, (115, 111)),
            (Warbird, 1, (512, 512)),
        ]);
        let s = survey(&w);
        let max = w.players[0].ship.max_energy;
        w.players[0].attached_to = Some(1);
        w.players[0].ship.energy = max / 3;
        assert!(keep_riding(&w, &s, ROOM, None, 0), "recharging");
        w.players[0].ship.energy = max;
        assert!(!keep_riding(&w, &s, ROOM, None, 0), "ready: rush");
        // An enemy ahead: go at half energy, or at once when he is close.
        w.players[0].ship.energy = max * 6 / 10;
        assert!(keep_riding(&w, &s, ROOM, None, 0));
        crate::warzone_nav::testkit::place(&mut w, 2, (138, 111));
        assert!(!keep_riding(&w, &s, ROOM, None, 0), "launch at him");
        w.players[0].ship.energy = max / 3;
        assert!(keep_riding(&w, &s, ROOM, None, 0));
        crate::warzone_nav::testkit::place(&mut w, 2, (122, 111));
        assert!(!keep_riding(&w, &s, ROOM, None, 0));
    }

    #[test]
    fn attackers_go_in_together() {
        assert!(rally(1, 4, false, 0), "first one waits");
        assert!(!rally(3, 4, false, 0), "enough");
        assert!(!rally(2, 2, false, 0), "everyone is here");
        assert!(!rally(1, 1, false, 0), "nobody to wait for");
        assert!(!rally(1, 4, true, 0), "help those inside");
        assert!(!rally(1, 4, false, RALLY_TICKS), "not for ever");
    }

    #[test]
    fn the_flag_room_is_rushed_together() {
        assert!(!rush(1, 5, 4, 0));
        assert!(!rush(3, 5, 4, 0));
        assert!(rush(4, 5, 4, 0), "a match for them");
        assert!(rush(3, 3, 6, 0), "all we have");
        assert!(rush(2, 5, 0, 0), "nobody home");
        assert!(rush(1, 5, 6, REGROUP_TICKS), "not for ever");
        assert!(!rush(0, 5, 0, REGROUP_TICKS));
    }

    #[test]
    fn no_waiting_when_they_are_about_to_win() {
        let mut w = world(&[(Warbird, 0, (112, 111)), (Warbird, 1, (148, 140))]);
        w.flag_game.flags = vec![FlagState::Carried { player: 1 }];
        w.players[1].ship.flags = 1;
        w.players[1].ship.flag_timer = 20_000;
        assert!(!last_chance(&w, 0));
        w.players[1].ship.flag_timer = 3_000;
        assert!(last_chance(&w, 0));
        assert!(!last_chance(&w, 1), "not for those who win");
        w.flag_game.flags.push(flag(500, 500, Some(0)));
        assert!(!last_chance(&w, 0), "one is ours: they can't win yet");
    }

    fn flag(x: i64, y: i64, owner: Option<u16>) -> FlagState {
        FlagState::OnMap { x, y, owner }
    }

    #[test]
    fn a_captured_room_is_kept_or_left() {
        // Owner: taking the enemy's flag room usually gives one team every
        // flag, and wins; otherwise take over, or go home if we have one.
        let mut w = world(&[(Warbird, 0, (148, 146)), (Warbird, 1, (512, 512))]);
        let home = Some((300, 300));
        w.flag_game.flags = vec![FlagState::Carried { player: 0 }, flag(300, 301, Some(0))];
        assert_eq!(
            after_capture(&w, 0, ROOM, home),
            Capture::TakeOver,
            "all ours, and no timer: they stay where he is"
        );
        // Minutes to hold two bases against their whole team: rather one.
        w.players[0].ship.flags = 1;
        w.players[0].ship.flag_timer = 20_000;
        assert_eq!(after_capture(&w, 0, ROOM, home), Capture::CarryHome);
        w.players[0].ship.flag_timer = 5_000;
        assert_eq!(after_capture(&w, 0, ROOM, home), Capture::TakeOver, "soon");
        w.players[0].ship.flag_timer = 20_000;
        assert_eq!(after_capture(&w, 0, ROOM, None), Capture::TakeOver);
        w.players[0].ship.flag_timer = 0;
        // One still loose, our base held, alone here: home.
        w.flag_game.flags.push(flag(600, 600, None));
        assert_eq!(after_capture(&w, 0, ROOM, home), Capture::CarryHome);
        // No base of our own (left): this is it.
        assert_eq!(after_capture(&w, 0, ROOM, None), Capture::TakeOver);
        w.flag_game.flags[1] = flag(300, 301, Some(1));
        assert_eq!(after_capture(&w, 0, ROOM, home), Capture::TakeOver);
    }

    #[test]
    fn carriers_gather_loose_flags_nearby() {
        let mut w = world(&[(Warbird, 0, (300, 300)), (Warbird, 1, (512, 512))]);
        w.players[0].ship.flags = 1;
        w.arena.flags.carry_flags = 1;
        w.flag_game.flags = vec![
            FlagState::Carried { player: 0 },
            flag(320, 300, None),
            flag(310, 300, Some(1)),
            flag(500, 300, None),
        ];
        let none = |_: usize| false;
        assert_eq!(another_flag(&w, 0, &[], &none), Some((2, (310, 300))));
        // One in a base is the attackers' business.
        assert_eq!(another_flag(&w, 0, &[(310, 310)], &none), None);
        w.players[0].ship.flags = ENOUGH_FLAGS;
        assert_eq!(another_flag(&w, 0, &[], &none), None);
        w.players[0].ship.flags = 1;
        crate::warzone_nav::testkit::place(&mut w, 1, (315, 305));
        assert_eq!(another_flag(&w, 0, &[], &none), None, "not under fire");
    }
}
