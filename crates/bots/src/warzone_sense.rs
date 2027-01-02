//! What a Warzone team knows together (owner, 2026-12-23: "automatic danger
//! checks", a "hive-mind"): where every shot in the air is going, where every
//! ship is going, and who is shooting at whom. Worked out once and shared by
//! all bots. Shots and ships are flown ahead with the game's own rules, so
//! the forecast is what will happen unless somebody changes his mind.

use crate::warzone_tree::{alive, position};
use crate::zero::math::{v2, Vector2f};
use sim::ship::Input;
use sim::weapon::{fly, Flight, WeaponKind, WEAPON_RADIUS};
use sim::world::{Event, World};
use sim::{UNITS_PER_PIXEL, UNITS_PER_TILE};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Shots are sampled this often (ticks), and flown ahead this far.
pub const STEP: u32 = 4;
pub const AHEAD: u32 = 96;
/// The forecast is made anew this often (ticks).
const REFRESH: u32 = 4;
/// Shots further than this (tiles) from everyone they could hurt don't
/// matter yet.
const FAR: i64 = 60;
/// Ships are looked ahead this often (ticks), this far.
pub const TRACK_STEP: u32 = 5;
pub const TRACK_AHEAD: u32 = 250;
/// Slower than this (tiles a second) a ship is taken to stay.
const MOVING: f32 = 3.0;
/// A ship is followed along a corridor when this near its middle (tiles).
const IN_CORRIDOR: f32 = 14.0;

/// One shot in the air (or a mine), and where it will be.
#[derive(Clone, Debug)]
pub struct Threat {
    pub frequency: u16,
    pub owner: u16,
    /// Position units every [`STEP`] ticks from the forecast's tick on.
    pub path: Vec<(i64, i64)>,
    /// Goes off against a wall there, at the path's end.
    pub blast: Option<(i64, i64)>,
    /// Damage of a direct hit (energy units).
    pub damage: i64,
    /// Half the side of the box it hits a ship's centre in, without the
    /// ship's own radius (units).
    pub reach: i64,
    /// How far its blast goes (pixels; 0: none).
    pub blast_pixels: i64,
    /// It goes off near a ship, not only on one.
    pub fuse: bool,
    pub mine: bool,
    pub age: u32,
}

/// Where a ship is expected (tiles), every [`TRACK_STEP`] ticks.
#[derive(Clone, Debug, Default)]
pub struct Track {
    pub at: Vec<Vector2f>,
    /// Following a corridor: it can't dodge much sideways.
    pub corridor: bool,
}

impl Track {
    pub fn after(&self, ticks: u32) -> Vector2f {
        let k = ticks as f32 / TRACK_STEP as f32;
        let i = (k as usize).min(self.at.len().saturating_sub(1));
        let j = (i + 1).min(self.at.len().saturating_sub(1));
        let a = self.at.get(i).copied().unwrap_or_default();
        let b = self.at.get(j).copied().unwrap_or_default();
        a + (b - a) * (k - i as f32).clamp(0.0, 1.0)
    }
}

/// Which enemies each team sees: any of its pilots, on screen or radar, by
/// the game's rules for cloak, stealth and X-radar.
#[derive(Clone, Debug, Default)]
pub struct Sight {
    /// (team, enemy): when last seen, and where (tiles).
    seen: BTreeMap<(u16, u16), (u32, Vector2f)>,
    tick: u32,
}

/// Seen this recently (ticks) counts as seen: teams look this often.
const LOOK_EVERY: u32 = 5;
/// Where an enemy was last seen is remembered this long (ticks).
const REMEMBER: u32 = 600;

impl Sight {
    fn look(&mut self, world: &World) {
        self.tick = world.tick;
        for q in world.players.iter().filter(|q| alive(q)) {
            let mut teams: Vec<u16> = Vec::new();
            for p in world.players.iter().filter(|p| alive(p)) {
                if p.frequency != q.frequency
                    && !teams.contains(&p.frequency)
                    && crate::perceive::can_see(world, p.id, q.id)
                {
                    teams.push(p.frequency);
                    self.seen
                        .insert((p.frequency, q.id), (world.tick, position(q)));
                }
            }
        }
        self.seen.retain(|&(_, id), s| {
            world.tick.wrapping_sub(s.0) <= REMEMBER
                && world.players.get(id as usize).is_some_and(alive)
        });
    }

    /// Does team `freq` see `enemy` now?
    pub fn sees(&self, freq: u16, enemy: u16) -> bool {
        self.seen
            .get(&(freq, enemy))
            .is_some_and(|s| self.tick.wrapping_sub(s.0) <= LOOK_EVERY)
    }

    /// Where it saw him last, if not long ago.
    pub fn last(&self, freq: u16, enemy: u16) -> Option<Vector2f> {
        self.seen.get(&(freq, enemy)).map(|s| s.1)
    }

    /// Somebody went out of sight near `at` a moment ago.
    pub fn lost_near(&self, freq: u16, at: Vector2f, range: f32) -> bool {
        self.seen.iter().any(|(&(f, _), s)| {
            f == freq && self.tick.wrapping_sub(s.0) > LOOK_EVERY && s.1.distance(at) <= range
        })
    }
}

/// The shared picture.
#[derive(Clone, Debug, Default)]
pub struct Picture {
    pub threats: Vec<Threat>,
    /// The tick `threats` was made for.
    pub threats_tick: u32,
    pub tracks: BTreeMap<u16, Track>,
    tracks_tick: u32,
    made: bool,
    /// The bases' corridors, mouth to flag room (the planner puts them in).
    pub corridors: Vec<Arc<Vec<Vector2f>>>,
    pub sight: Sight,
    /// Whom each pilot is fighting.
    pub fighting: BTreeMap<u16, u16>,
    /// Who last hurt, or shelled the ground near, each pilot: by whom, when.
    pub shelled: BTreeMap<u16, (u16, u32)>,
    seen_tick: u32,
}

/// The gravity a player's bombs feel.
fn bomb_gravity(world: &World, owner: u16) -> i16 {
    if !world.arena.weapons.gravity_bombs {
        return 0;
    }
    world
        .players
        .get(owner as usize)
        .map_or(0, |p| world.ships[p.kind.index()].weapons.gravity)
}

impl Picture {
    /// Bring it up to date; cheap when it is.
    pub fn refresh(&mut self, world: &World) {
        if self.seen_tick != world.tick || !self.made {
            self.seen_tick = world.tick;
            self.notice(world);
        }
        if !self.made || world.tick.wrapping_sub(self.sight.tick) >= LOOK_EVERY {
            self.sight.look(world);
        }
        if !self.made || world.tick.wrapping_sub(self.threats_tick) >= REFRESH {
            self.threats_tick = world.tick;
            self.threats = threats(world);
        }
        if !self.made || world.tick.wrapping_sub(self.tracks_tick) >= 10 {
            self.tracks_tick = world.tick;
            self.tracks = world
                .players
                .iter()
                .filter(|p| alive(p))
                .map(|p| (p.id, track(world, p.id, &self.corridors)))
                .collect();
            self.fighting
                .retain(|&id, t| self.tracks.contains_key(&id) && self.tracks.contains_key(t));
        }
        self.made = true;
    }

    /// How many teammates of `me` fight `enemy` now.
    pub fn others_on(&self, me: u16, enemy: u16) -> usize {
        self.fighting
            .iter()
            .filter(|(&id, &t)| id != me && t == enemy)
            .count()
    }

    /// Who shelled `id` within the last `ticks`.
    pub fn shelled_by(&self, id: u16, ticks: u32) -> Option<u16> {
        self.shelled
            .get(&id)
            .filter(|(_, at)| self.seen_tick.wrapping_sub(*at) <= ticks)
            .map(|s| s.0)
    }

    /// Hits and near misses this tick.
    fn notice(&mut self, world: &World) {
        for e in &world.events {
            match e {
                Event::Damaged { player, by, .. } if player != by => {
                    self.shelled.insert(*player, (*by, world.tick));
                }
                Event::Explosion(x) if x.kind.bomb().is_some() => {
                    for p in world.players.iter().filter(|p| alive(p)) {
                        let near = (p.ship.x - x.x).abs().max((p.ship.y - x.y).abs());
                        if p.frequency != x.frequency && near <= 9 * UNITS_PER_TILE {
                            self.shelled.insert(p.id, (x.owner, world.tick));
                        }
                    }
                }
                Event::Killed { player, .. } => {
                    self.shelled.remove(player);
                }
                _ => {}
            }
        }
    }
}

/// Every shot worth knowing about, flown ahead.
fn threats(world: &World) -> Vec<Threat> {
    let a = &world.arena.weapons;
    let mut out = Vec::new();
    for w in &world.weapons.list {
        if w.harmless {
            continue;
        }
        let (damage, reach, blast_pixels, fuse, mine) = match &w.kind {
            WeaponKind::Bullet(b) | WeaponKind::BouncingBullet(b) => (
                a.bullet_damage_level as i64 + a.bullet_damage_upgrade as i64 * b.level as i64,
                WEAPON_RADIUS,
                0,
                false,
                false,
            ),
            WeaponKind::Shrapnel { level, .. } => (
                (a.bullet_damage_level as i64 + a.bullet_damage_upgrade as i64 * *level as i64)
                    * a.shrapnel_damage_percent as i64
                    / 1000,
                WEAPON_RADIUS,
                0,
                false,
                false,
            ),
            WeaponKind::Burst { .. } => {
                (a.burst_damage_level as i64, WEAPON_RADIUS, 0, false, false)
            }
            WeaponKind::Bomb(b) | WeaponKind::ProximityBomb(b) | WeaponKind::Thor(b) => {
                let fuse = !matches!(w.kind, WeaponKind::Bomb(_));
                let level = if matches!(w.kind, WeaponKind::Thor(_)) {
                    3
                } else {
                    b.level as i64
                };
                let reach = if fuse {
                    world.weapons.sensor_reach(&w.kind, &world.arena).max(0)
                } else {
                    WEAPON_RADIUS
                };
                let wider = world.as_original() && matches!(w.kind, WeaponKind::Thor(_));
                let pixels = a.bomb_explode_pixels as i64 * (1 + level + i64::from(wider));
                (a.bomb_damage_level as i64, reach, pixels, fuse, b.mine)
            }
            _ => continue,
        };
        let matters = world.players.iter().any(|p| {
            alive(p)
                && p.frequency != w.frequency
                && (p.ship.x - w.x).abs().max((p.ship.y - w.y).abs()) <= FAR * UNITS_PER_TILE
        });
        if !matters {
            continue;
        }
        let mut path = Vec::with_capacity((AHEAD / STEP) as usize + 1);
        path.push((w.x, w.y));
        let mut blast = None;
        if mine {
            // Stays put (one point stands for all).
        } else {
            let gravity = bomb_gravity(world, w.owner);
            let mut shot = *w;
            for t in 1..=AHEAD {
                match fly(&world.map, &mut shot, gravity) {
                    Flight::Flying => {
                        if t % STEP == 0 {
                            path.push((shot.x, shot.y));
                        }
                    }
                    Flight::Wall => {
                        path.push((shot.x, shot.y));
                        blast = Some((shot.x, shot.y));
                        break;
                    }
                    Flight::Gone => break,
                }
            }
        }
        out.push(Threat {
            frequency: w.frequency,
            owner: w.owner,
            path,
            blast,
            damage,
            reach,
            blast_pixels,
            fuse,
            mine,
            age: w.age,
        });
    }
    out
}

/// Where player `id` will be if he carries on: coasting, or along the
/// corridor he is flying through.
pub fn track(world: &World, id: u16, corridors: &[Arc<Vec<Vector2f>>]) -> Track {
    let p = &world.players[id as usize];
    let here = position(p);
    let n = (TRACK_AHEAD / TRACK_STEP) as usize + 1;
    let v = v2(p.ship.vx as f32, p.ship.vy as f32) * (100.0 / UNITS_PER_TILE as f32);
    let speed = v.length();
    if speed < MOVING || p.attached_to.is_some() {
        return Track {
            at: vec![here; n],
            corridor: false,
        };
    }
    // Along a corridor?
    let along = corridors
        .iter()
        .filter_map(|c| {
            let (i, d) = c
                .iter()
                .enumerate()
                .map(|(i, q)| (i, q.distance(here)))
                .min_by(|a, b| a.1.total_cmp(&b.1))?;
            (d <= IN_CORRIDOR).then_some((d, i, c))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0));
    if let Some((_, i, c)) = along {
        let a = c[i.saturating_sub(4)];
        let b = c[(i + 4).min(c.len() - 1)];
        let way = b - a;
        let len = way.length();
        let with = if len > 0.0 {
            way.dot(v) / (len * speed)
        } else {
            0.0
        };
        if with.abs() > 0.3 {
            // His distance to the middle shrinks as he goes round corners.
            let aside = here - c[i];
            let mut at = Vec::with_capacity(n);
            let mut k = i;
            let mut left = 0.0f32;
            at.push(here);
            for s in 1..n {
                left += speed * TRACK_STEP as f32 / 100.0;
                loop {
                    let next = if with > 0.0 { k + 1 } else { k.wrapping_sub(1) };
                    let Some(q) = c.get(next) else { break };
                    let d = q.distance(c[k]);
                    if d > left {
                        break;
                    }
                    left -= d;
                    k = next;
                }
                let keep = (1.0 - s as f32 / 12.0).max(0.0);
                at.push(c[k] + aside * keep);
            }
            return Track { at, corridor: true };
        }
    }
    // Coasting, with the walls in the way.
    let settings = &world.ships[p.kind.index()];
    let mut ship = p.ship;
    let mut at = Vec::with_capacity(n);
    at.push(here);
    for t in 1..=TRACK_AHEAD.min(150) {
        ship.integrate(settings, &world.arena, &world.map);
        if t % TRACK_STEP == 0 {
            at.push(v2(
                ship.x as f32 / UNITS_PER_TILE as f32,
                ship.y as f32 / UNITS_PER_TILE as f32,
            ));
        }
    }
    let last = *at.last().unwrap_or(&here);
    at.resize(n, last);
    Track {
        at,
        corridor: false,
    }
}

/// What a flight would cost.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Danger {
    /// Damage taken, as a share of the energy at hand (1: dead).
    pub hurt: f32,
    /// When the first of it lands (ticks).
    pub first: u32,
}

/// The shots that could reach player `id` within the forecast.
/// `react`: shots younger than this (ticks) haven't been noticed yet.
pub fn near_threats<'a>(
    world: &World,
    picture: &'a Picture,
    id: u16,
    mines: bool,
    react: u32,
) -> Vec<&'a Threat> {
    let p = &world.players[id as usize];
    let r = world.ships[p.kind.index()].radius_pixels() * UNITS_PER_PIXEL;
    // As far as he can get in the time, at most.
    let run = 9 * UNITS_PER_TILE + (p.ship.vx.abs() + p.ship.vy.abs()) * AHEAD as i64;
    picture
        .threats
        .iter()
        .filter(|t| t.frequency != p.frequency && (t.mine || t.age >= react) && (mines || !t.mine))
        .filter(|t| {
            let reach = run + r + t.reach.max(t.blast_pixels * UNITS_PER_PIXEL);
            t.path
                .iter()
                .any(|&(x, y)| (x - p.ship.x).abs() <= reach && (y - p.ship.y).abs() <= reach)
        })
        .collect()
}

/// Fly player `id`'s ship ahead: `keys` for `hold` ticks, then coasting,
/// `ticks` in all. Calls `each(tick, ship)` every [`STEP`] ticks; stops when
/// it says so.
pub fn fly_ship(
    world: &World,
    id: u16,
    keys: Input,
    hold: u32,
    ticks: u32,
    mut each: impl FnMut(u32, &sim::ship::Ship) -> bool,
) {
    let p = &world.players[id as usize];
    let settings = &world.ships[p.kind.index()];
    let mut ship = p.ship;
    let coast = Input::NONE;
    for t in 1..=ticks {
        // The world moves, then steers.
        ship.integrate(settings, &world.arena, &world.map);
        let k = if t <= hold { keys } else { coast };
        ship.control(k, settings, &world.arena, &world.map);
        if t % STEP == 0 && !each(t, &ship) {
            return;
        }
    }
}

/// The damage flying so would bring: `path[i]` is the ship's centre (units)
/// after `(i + 1) * STEP` ticks.
pub fn danger(
    world: &World,
    picture: &Picture,
    id: u16,
    near: &[&Threat],
    path: &[(i64, i64)],
) -> Danger {
    let p = &world.players[id as usize];
    let r = world.ships[p.kind.index()].radius_pixels() * UNITS_PER_PIXEL;
    let late = (world.tick.wrapping_sub(picture.threats_tick) / STEP) as usize;
    let energy = p.ship.energy.max(1) as f32;
    let flagger = if p.ship.flags > 0 {
        world.arena.flags.flagger_damage_percent as i64
    } else {
        1000
    };
    let mut out = Danger {
        hurt: 0.0,
        first: u32::MAX,
    };
    let splash = |t: &Threat, d: i64| -> i64 {
        let d = d / UNITS_PER_PIXEL;
        if t.blast_pixels > d {
            (t.blast_pixels - d) * (t.damage / t.blast_pixels.max(1))
        } else {
            0
        }
    };
    for t in near {
        let mut hurt = 0i64;
        let mut when = 0u32;
        // Its fuse has seen us: it goes off when we are nearest.
        let mut nearest: Option<(i64, i64)> = None;
        for (i, &(x, y)) in path.iter().enumerate() {
            let k = if t.mine { 0 } else { i + 1 + late };
            let Some(&(wx, wy)) = t.path.get(k) else {
                break;
            };
            // (Ships and fuses are square, blasts are round.)
            let d = (wx - x).abs().max((wy - y).abs());
            let far = crate::maths::round(wx - x, wy - y);
            let tick = (i as u32 + 1) * STEP;
            if t.blast.is_some() && k + 1 == t.path.len() {
                hurt = hurt.max(splash(t, far));
                when = tick;
                break;
            }
            if d < r + WEAPON_RADIUS && t.blast_pixels > 0 && !t.fuse {
                hurt = splash(t, far);
                when = tick;
                break;
            }
            if t.fuse {
                if d < r + t.reach || nearest.is_some() {
                    match nearest {
                        Some((n, far)) if d > n => {
                            hurt = splash(t, far);
                            when = tick;
                            break;
                        }
                        _ => nearest = Some((d, far)),
                    }
                }
            } else if d < r + t.reach {
                hurt = t.damage;
                when = tick;
                break;
            }
        }
        if hurt == 0 {
            if let Some((_, far)) = nearest {
                hurt = splash(t, far);
                when = path.len() as u32 * STEP;
            }
        }
        if hurt > 0 {
            out.hurt += (hurt * flagger / 1000) as f32 / energy;
            out.first = out.first.min(when);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::warzone_nav::testkit::world;
    use sim::settings::ShipKind::*;

    /// Player 1 fires a bomb at player 0 along the corridor.
    fn bombed() -> World {
        let mut w = world(&[(Warbird, 0, (140, 111)), (Warbird, 1, (130, 111))]);
        w.players[1].ship.rotation = 10_000;
        w.players[1].ship.bombs = 2;
        let mut keys = vec![Input::NONE; 2];
        keys[1].bomb = true;
        w.step(&keys);
        for _ in 0..8 {
            w.step(&[Input::NONE; 2]);
        }
        assert!(!w.weapons.list.is_empty());
        w
    }

    #[test]
    fn the_forecast_is_what_happens() {
        let mut w = bombed();
        let mut pic = Picture::default();
        pic.refresh(&w);
        let t = pic.threats[0].clone();
        assert!(t.blast_pixels > 0);
        for ahead in t.path.iter().skip(1).take(5) {
            for _ in 0..STEP {
                w.step(&[Input::NONE; 2]);
            }
            let real = &w.weapons.list[0];
            assert_eq!(*ahead, (real.x, real.y));
        }
    }

    #[test]
    fn sitting_in_a_bombs_way_is_seen_to_hurt() {
        let w = bombed();
        let mut pic = Picture::default();
        pic.refresh(&w);
        let near = near_threats(&w, &pic, 0, true, 4);
        assert_eq!(near.len(), 1);
        let here = (w.players[0].ship.x, w.players[0].ship.y);
        let stay = danger(&w, &pic, 0, &near, &[here; 24]);
        assert!(stay.hurt > 0.2, "{stay:?}");
        let aside = (here.0 + 60 * UNITS_PER_TILE, here.1);
        assert_eq!(danger(&w, &pic, 0, &near, &[aside; 24]).hurt, 0.0);
        // Its own side is not hurt by it.
        assert!(near_threats(&w, &pic, 1, true, 4).is_empty());
    }

    #[test]
    fn a_ship_in_a_corridor_is_followed_round_the_corner() {
        let mut w = world(&[(Warbird, 0, (120, 111))]);
        w.players[0].ship.vx = 1600; // 10 tiles a second
        let corridor: Vec<Vector2f> = (106..148)
            .map(|x| v2(x as f32 + 0.5, 111.5))
            .chain((112..147).map(|y| v2(148.5, y as f32 + 0.5)))
            .collect();
        let t = track(&w, 0, &[Arc::new(corridor)]);
        assert!(t.corridor);
        let soon = t.after(100);
        assert!(
            (soon.x - 130.5).abs() < 1.5 && (soon.y - 111.5).abs() < 1.0,
            "{soon:?}"
        );
        // 48 tiles on would be through the wall: he is round the corner.
        w.players[0].ship.vx = 3200;
        let t = track(&w, 0, &t_corridor());
        let later = t.after(200);
        assert!(
            (later.x - 148.5).abs() < 1.0 && later.y > 120.0,
            "{later:?}"
        );
    }

    fn t_corridor() -> Vec<Arc<Vec<Vector2f>>> {
        vec![Arc::new(
            (106..148)
                .map(|x| v2(x as f32 + 0.5, 111.5))
                .chain((112..147).map(|y| v2(148.5, y as f32 + 0.5)))
                .collect(),
        )]
    }

    #[test]
    fn a_hidden_ship_is_hidden_until_somebody_has_x_radar() {
        use sim::ship::flags;
        let mut w = world(&[
            (Warbird, 0, (112, 111)),
            (Warbird, 0, (114, 112)),
            (Spider, 1, (124, 111)),
        ]);
        let mut pic = Picture::default();
        pic.refresh(&w);
        assert!(pic.sight.sees(0, 2));
        w.players[2].ship.status |= flags::CLOAK | flags::STEALTH;
        w.tick += 50;
        pic.refresh(&w);
        assert!(!pic.sight.sees(0, 2));
        assert!(pic.sight.last(0, 2).is_some(), "remembered");
        assert!(pic.sight.lost_near(0, v2(120.0, 111.0), 20.0));
        // One pilot's X-radar is the whole team's.
        w.players[1].ship.status |= flags::XRADAR;
        w.tick += 50;
        pic.refresh(&w);
        assert!(pic.sight.sees(0, 2));
    }
}
