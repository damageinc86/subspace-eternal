//! Ships flown on another computer (LAN play, owner 2026-12-23).
//!
//! As in Continuum, each player's own computer decides what happens to his
//! ship. Here such a ship only moves on by itself between the positions that
//! arrive: it isn't controlled, hurt, killed, repelled, warped or prized, and
//! picks up nothing. Shots still hit and explode on it.
//!
//! A new position is already old when it arrives. It is moved ahead tick by
//! tick, walls and all, by its age; then the ship slides there within 200 ms,
//! or jumps when it is 4 tiles off or just appeared (nullspace,
//! `PlayerManager::OnPositionPacket`).

use crate::duty::StrikeKind;
use crate::flaggame::FlagState;
use crate::map::Brick;
use crate::settings::ShipKind;
use crate::ship::ENERGY_UNITS;
use crate::weapon::{BombWeapon, Class, Explosion, Weapon, WeaponKind, Weapons};
use crate::world::{Event, World};
use crate::{UNITS_PER_PIXEL, UNITS_PER_TILE};

/// How long a ship slides to its corrected place, in ticks.
pub const SLIDE_TICKS: u8 = 20;
/// From this far off (on either axis) it jumps instead.
const JUMP: i64 = 4 * UNITS_PER_TILE;

/// What is left of a remote ship's slide.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Slide {
    ticks: u8,
    x: i64,
    y: i64,
}

impl Slide {
    /// This tick's share of the way.
    pub(crate) fn step(&mut self) -> (i64, i64) {
        if self.ticks == 0 {
            return (0, 0);
        }
        let n = i64::from(self.ticks);
        let part = (self.x / n, self.y / n);
        self.ticks -= 1;
        self.x -= part.0;
        self.y -= part.1;
        part
    }
}

/// Who decides what in this world.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Role {
    /// Playing alone: everything happens here.
    #[default]
    Alone,
    /// A player's computer in a LAN game: decides for his ship. Doors,
    /// flags, bricks and new greens come from the host.
    Member,
    /// The computer that runs the zone: decides for the bots and for
    /// everything shared; every person's ship is a remote one.
    Host,
}

/// A shot as it left the ship.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shot {
    pub player: u16,
    pub kind: WeaponKind,
    /// Whole pixels.
    pub x: i64,
    pub y: i64,
    pub vx: i64,
    pub vy: i64,
    pub direction: u8,
    /// Fired in a no-weapons region.
    pub harmless: bool,
    /// The world tick it was fired on.
    pub tick: u32,
}

/// What blew a ship up: a shot, as the computer that decided saw it go off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Blow {
    pub owner: u16,
    pub weapon: Class,
    /// Whole pixels: where it went off.
    pub x: i64,
    pub y: i64,
    /// The world tick it was fired on.
    pub tick: u32,
}

/// Two computers agree on when a shot was fired to within so many ticks.
const SAME_SHOT: u32 = 5;
/// It is at most so many ticks' flight from where it went off there, and this
/// much more: nobody gets to move shots about by what he says.
const SAME_WAY: i64 = 60;
const SAME_SPOT: i64 = 32 * UNITS_PER_PIXEL;
/// How long a death waits for its shot, which may come after it, in ticks.
const BLOW_WAITS: u32 = 100;
/// So lately what hit him still belongs to his death, in ticks; and so near a
/// blast shows by itself what it did to him.
const JUST_NOW: u32 = 25;
const IN_SIGHT: i64 = 64 * UNITS_PER_PIXEL;

/// Something the other computers must hear.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sent {
    Shot(Shot),
    /// A ship flown here died.
    Died {
        player: u16,
        killer: u16,
        tick: u32,
        /// `None`: no shot did it (a game mode).
        blow: Option<Blow>,
    },
    /// Member: we took the green at (`px`, `py`).
    Picked {
        px: i64,
        py: i64,
    },
    /// Host: a ship flown here took a green: his teammates may get it too.
    Took {
        player: u16,
        prize: i32,
    },
    /// Member: we used a brick, where we are.
    Brick {
        player: u16,
    },
    /// Member: we used a rocket or placed a portal.
    Rocket {
        player: u16,
    },
    Portal {
        player: u16,
    },
    /// Member: somebody else's ship no longer rides on ours.
    DropRider {
        player: u16,
    },
    /// Member: `by`'s weapon did `amount` energy points of damage to us.
    Hurt {
        by: u16,
        weapon: Class,
        amount: u32,
    },
    /// Host: brick tiles laid.
    Bricks {
        player: u16,
        frequency: u16,
        ticks: u32,
        tiles: Vec<(i64, i64)>,
    },
    /// Host: a remote ship is to move (a game mode's warp).
    Warp {
        player: u16,
        x: i64,
        y: i64,
        reset: bool,
    },
    ToStart {
        player: u16,
        reset: bool,
    },
    /// A ship flown here attacks (Killer Wasp).
    Strike(ToldStrike),
    /// The shield of a ship flown here stopped `by`'s attack; `left` more.
    Shield {
        player: u16,
        by: u16,
        left: u8,
    },
    /// Member: a key for the game mode went down, while it has our ship in hand.
    Press(Key),
    /// Host: a remote player is to go on this team, or to watch (a game
    /// mode's doing).
    Order {
        player: u16,
        frequency: u16,
        watch: bool,
    },
    /// Host: a remote ship may have no more items than these.
    Limit {
        player: u16,
        items: [u8; 7],
    },
    /// Host: a remote ship is to blow up (a game mode's doing).
    Doom {
        player: u16,
    },
}

/// Keys a game mode hears of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Fire,
    Left,
    Right,
}

/// An attack as it began.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ToldStrike {
    pub player: u16,
    pub kind: StrikeKind,
    /// Whole pixels.
    pub x: i64,
    pub y: i64,
    pub direction: u8,
    /// Ticks until his next one.
    pub ready_in: u32,
    /// The world tick it began on.
    pub tick: u32,
}

/// A ship as its own computer reported it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RemoteState {
    /// Whole pixels.
    pub x: i64,
    pub y: i64,
    /// Pixels per 10 seconds.
    pub vx: i64,
    pub vy: i64,
    /// One of 40 directions.
    pub direction: u8,
    /// Toggles that are on (`ship::flags`).
    pub status: u8,
    /// It just appeared or warped.
    pub flash: bool,
    /// Whole energy points; `None`: not for us to know.
    pub energy: Option<u32>,
    pub bounty: u16,
    /// Items aboard, for those who watch him.
    pub items: Option<Items>,
}

/// What a ship carries.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Items {
    pub repels: u8,
    pub bursts: u8,
    pub decoys: u8,
    pub thors: u8,
    pub bricks: u8,
    pub rockets: u8,
    pub portals: u8,
    /// Running now.
    pub super_power: bool,
    pub shields: bool,
}

impl World {
    /// Do `f`, something that came from another computer between two ticks;
    /// its events belong to the next tick.
    pub fn outside<T>(&mut self, f: impl FnOnce(&mut World) -> T) -> T {
        let before = std::mem::take(&mut self.events);
        let out = f(self);
        let new = std::mem::replace(&mut self.events, before);
        self.arrived.extend(new);
        out
    }

    /// A player flown on another computer enters; his ship shows from his
    /// first position on.
    pub fn add_remote(&mut self, kind: ShipKind, frequency: u16) -> u16 {
        let id = self.add_player(kind, frequency);
        self.players[id as usize].remote = Some(Slide::default());
        id
    }

    /// A game mode puts player `id` on team `frequency`, wherever he is flown.
    pub fn assign(&mut self, id: u16, frequency: u16) {
        self.change_frequency(id, frequency);
        self.order(id);
    }

    /// It takes him, who watched, into play on team `frequency`.
    pub fn enter(&mut self, id: u16, frequency: u16) {
        self.players[id as usize].spectating = false;
        self.assign(id, frequency);
    }

    /// It takes him out of play: he watches.
    pub fn bench(&mut self, id: u16) {
        self.spectate(id, true);
        self.order(id);
    }

    /// It says so to his own computer.
    pub fn order(&mut self, id: u16) {
        let p = &self.players[id as usize];
        if p.remote.is_some() {
            self.sent.push(Sent::Order {
                player: id,
                frequency: p.frequency,
                watch: p.spectating,
            });
        }
    }

    /// His ship may have no more than so many repels, bursts, decoys, thors,
    /// bricks, rockets and portals: his own computer sees to it.
    pub fn limit(&mut self, id: u16, items: [u8; 7]) {
        if self.players[id as usize].remote.is_some() {
            self.sent.push(Sent::Limit { player: id, items });
        }
    }

    /// He changed ship or team, or started or stopped watching. `entries`:
    /// his [`Player::entries`](crate::player::Player::entries).
    pub fn set_remote(
        &mut self,
        id: u16,
        kind: ShipKind,
        frequency: u16,
        spectating: bool,
        entries: u8,
    ) {
        let p = self.players[id as usize];
        // (A mode that has the ships in hand changes them where they are.)
        if self.duty(id).is_some() && !p.spectating && !spectating {
            if p.kind != kind {
                self.refit(id, kind);
            }
        } else if p.kind != kind || p.entries != entries {
            self.change_ship(id, kind);
        }
        if p.spectating != spectating {
            self.spectate(id, spectating);
        }
        if self.players[id as usize].frequency != frequency {
            if !spectating {
                self.change_frequency(id, frequency);
            }
            let p = &mut self.players[id as usize];
            p.frequency = frequency;
            p.ship.frequency = frequency;
        }
        let p = &mut self.players[id as usize];
        p.entries = entries;
        p.unheard &= !p.spectating;
    }

    /// Nothing was heard of remote player `id` for a while (he is far away,
    /// or his connection hangs): his ship is gone until it is heard of
    /// again, instead of flying on without him.
    pub fn lose_sight(&mut self, id: u16) {
        let p = &mut self.players[id as usize];
        if p.remote.is_some() && p.in_game && !p.is_dead() && !p.left {
            p.in_game = false;
            p.unheard = true;
        }
    }

    /// Position `s` arrived, `age` ticks old.
    pub fn move_remote(&mut self, id: u16, s: &RemoteState, age: u32) {
        let i = id as usize;
        let settings = self.ships[self.players[i].kind.index()];
        let p = &mut self.players[i];
        if p.left || p.spectating || p.remote.is_none() {
            return;
        }
        if p.is_dead() {
            // He is back.
            p.enter_delay = 0;
            p.explosion_ticks = 0;
            p.in_game = false;
        }
        let from = (p.ship.x, p.ship.y);
        let mut ship = p.ship;
        ship.x = s.x * UNITS_PER_PIXEL;
        ship.y = s.y * UNITS_PER_PIXEL;
        (ship.vx, ship.vy) = (s.vx, s.vy);
        ship.rotation = i64::from(s.direction) * 1000;
        ship.status = s.status;
        if let Some(energy) = s.energy {
            ship.energy = energy * ENERGY_UNITS;
        }
        ship.bounty = s.bounty;
        if let Some(items) = s.items {
            ship.repels = items.repels;
            ship.bursts = items.bursts;
            ship.decoys = items.decoys;
            ship.thors = items.thors;
            ship.bricks = items.bricks;
            ship.rockets = items.rockets;
            ship.portals = items.portals;
            ship.super_ticks = items.super_power.into();
            ship.shield_ticks = items.shields.into();
        }
        for _ in 0..age {
            ship.integrate(&settings, &self.arena, &self.map);
        }
        let (dx, dy) = (ship.x - from.0, ship.y - from.1);
        p.ship = ship;
        let far = dx.abs() >= JUMP || dy.abs() >= JUMP;
        if s.flash || far || !p.in_game {
            p.remote = Some(Slide::default());
        } else {
            (p.ship.x, p.ship.y) = from;
            p.remote = Some(Slide {
                ticks: SLIDE_TICKS,
                x: dx,
                y: dy,
            });
        }
        p.in_game = true;
        p.unheard = false;
        if s.flash {
            p.flash();
        }
    }

    /// `kind` as strong as player `id`'s ship can fire it at most.
    pub fn allowed(&self, id: u16, mut kind: WeaponKind) -> WeaponKind {
        let s = &self.ships[self.players[id as usize].kind.index()].weapons;
        let f = &self.arena.flags;
        let guns =
            (s.max_guns.max(s.initial_guns).max(1) - 1 + u8::from(f.flagger_gun_upgrade)).min(3);
        let bombs =
            (s.max_bombs.max(s.initial_bombs).max(1) - 1 + u8::from(f.flagger_bomb_upgrade)).min(3);
        match &mut kind {
            WeaponKind::Bullet(b) | WeaponKind::BouncingBullet(b) => b.level = b.level.min(guns),
            WeaponKind::Bomb(b) | WeaponKind::ProximityBomb(b) => {
                b.level = b.level.min(bombs);
                b.shrapnel_count = b.shrapnel_count.min(s.shrapnel_max);
                b.remaining_bounces = b.remaining_bounces.min(s.bomb_bounce_count.into());
                b.bouncer &= s.bomb_bounce_count > 0;
                b.emp &= s.emp_bomb;
            }
            WeaponKind::Thor(b) => {
                *b = BombWeapon {
                    rng_seed: b.rng_seed,
                    ..BombWeapon::new(0, false, false, 0)
                }
            }
            _ => {}
        }
        kind
    }

    /// Remote player `shot.player` fired, `age` ticks ago: the shot appears
    /// where it is by now, having hit what was in its way.
    pub fn fire_remote(&mut self, shot: &Shot, age: u32) {
        let i = shot.player as usize;
        let Some(p) = self
            .players
            .get(i)
            .filter(|p| !p.left && !p.spectating && p.remote.is_some())
        else {
            return;
        };
        let settings = self.ships[p.kind.index()];
        // A repel pushes other shots too: it starts when we hear of it.
        let age = if shot.kind == WeaponKind::Repel {
            0
        } else {
            age
        };
        // On its own, so that nothing else moves while it catches up.
        let mut alone = Weapons::default();
        alone.own_rules = self.own_rules;
        std::mem::swap(&mut alone, &mut self.weapons);
        let others = std::mem::take(&mut alone.list);
        alone.spawn(
            shot.player,
            p.frequency,
            &settings,
            &self.arena,
            shot.x * UNITS_PER_PIXEL,
            shot.y * UNITS_PER_PIXEL,
            shot.vx,
            shot.vy,
            u32::from(shot.direction),
            shot.kind,
        );
        for w in &mut alone.list {
            w.harmless = shot.harmless;
            w.fired_tick = self.tick.wrapping_sub(age);
        }
        self.events.push(Event::Fired {
            player: shot.player,
            kind: shot.kind,
        });
        for _ in 0..age {
            self.weapons_tick(&mut alone);
        }
        let mut list = others;
        list.append(&mut alone.list);
        alone.list = list;
        self.weapons = alone;
        // His victim's death came first.
        let now = self.tick;
        let waiting = self.blows.len();
        self.blows.retain(|b| now.wrapping_sub(b.2) < BLOW_WAITS);
        self.blow_log[2] += (waiting - self.blows.len()) as u32;
        for (victim, blow, at) in std::mem::take(&mut self.blows) {
            if blow.owner != shot.player || !self.end_shot(victim, &blow) {
                self.blows.push((victim, blow, at));
            }
        }
    }

    /// What became of the shots named by deaths since the last time, for the
    /// session log.
    pub fn take_blow_log(&mut self) -> String {
        let [flying, again, never] = std::mem::take(&mut self.blow_log);
        format!("{flying}/{again}/{never}")
    }

    /// These went off just now: a death told later may be the work of one.
    pub(crate) fn remember_gone(&mut self, explosions: &[Explosion]) {
        let now = self.tick;
        self.gone.retain(|g| now.wrapping_sub(g.1) < BLOW_WAITS);
        self.gone.extend(explosions.iter().map(|e| (*e, now)));
    }

    /// The shot that killed `victim` elsewhere ends here too, if it still
    /// flies: where it did there. Else it would go on through the explosion,
    /// and nobody would see what hit him. If it has ended already, but not on
    /// him, it shows on him as well (the picture only: it hurts nobody twice).
    fn end_shot(&mut self, victim: u16, blow: &Blow) -> bool {
        let (x, y) = (blow.x * UNITS_PER_PIXEL, blow.y * UNITS_PER_PIXEL);
        // (A repel makes a bomb of a mine.)
        let class = |c| if c == Class::Mine { Class::Bomb } else { c };
        let off = |w: &Weapon| (w.fired_tick.wrapping_sub(blow.tick) as i32).unsigned_abs();
        let far = |w: &Weapon| (w.x - x).abs().max((w.y - y).abs());
        let found = (self.weapons.list.iter().enumerate())
            .filter(|(_, w)| {
                w.owner == blow.owner
                    && Class::of(&w.kind).map(class) == Some(class(blow.weapon))
                    && off(w) <= SAME_SHOT
                    && far(w) <= w.vx.abs().max(w.vy.abs()) * SAME_WAY + SAME_SPOT
            })
            .min_by_key(|(_, w)| (off(w), far(w)))
            .map(|(i, _)| i);
        let Some(i) = found else {
            let now = self.tick;
            let same = |e: &Explosion| {
                e.owner == blow.owner
                    && Class::of(&e.kind).map(class) == Some(class(blow.weapon))
                    && (e.fired_tick.wrapping_sub(blow.tick) as i32).unsigned_abs() <= SAME_SHOT
            };
            let gone: Vec<(Explosion, u32)> = (self.gone.iter())
                .map(|(e, at)| (*e, now.wrapping_sub(*at)))
                .filter(|(e, ago)| same(e) && *ago < BLOW_WAITS)
                .collect();
            let Some((last, _)) = gone.last() else {
                return false;
            };
            let on_him = |(e, ago): &(Explosion, u32)| {
                let near = (e.x - x).abs().max((e.y - y).abs()) < IN_SIGHT;
                *ago < JUST_NOW && (e.hit_player == Some(victim) || e.kind.bomb().is_some() && near)
            };
            if !gone.iter().any(on_him) {
                self.blow_log[1] += 1;
                let hit_player = Some(victim);
                self.events.push(Event::Explosion(Explosion {
                    x,
                    y,
                    hit_player,
                    ..*last
                }));
            }
            return true;
        };
        self.blow_log[0] += 1;
        let mut explosions = Vec::new();
        (self.weapons).go_off(i, (x, y), victim, &self.arena, &mut explosions);
        self.explode_all(&explosions);
        true
    }

    /// Remote player `id` died at `s`, killed by `killer`, by `blow`.
    pub fn died_remote(&mut self, id: u16, killer: u16, s: &RemoteState, blow: Option<Blow>) {
        let p = &mut self.players[id as usize];
        if p.left || p.spectating || p.remote.is_none() || p.is_dead() {
            return;
        }
        p.remote = Some(Slide::default());
        p.in_game = true;
        p.unheard = false;
        p.ship.x = s.x * UNITS_PER_PIXEL;
        p.ship.y = s.y * UNITS_PER_PIXEL;
        (p.ship.vx, p.ship.vy) = (s.vx, s.vy);
        p.ship.bounty = s.bounty;
        // (Only for the eyes of a player: the zone's own shots fly as they do.)
        if let Some(blow) = blow.filter(|_| self.role == Role::Member) {
            if !self.end_shot(id, &blow) {
                self.blows.push((id, blow, self.tick));
            }
        }
        self.kill(id as usize, killer);
    }

    /// A hit of `damage` energy units on a ship flown here, for the
    /// host's stats.
    pub(crate) fn tell_hurt(&mut self, player: u16, by: u16, weapon: Class, damage: i64) {
        if self.role == Role::Member && self.players[player as usize].remote.is_none() {
            let amount = (damage / ENERGY_UNITS as i64) as u32;
            self.sent.push(Sent::Hurt { by, weapon, amount });
        }
    }

    /// The host says who rides on whom.
    pub fn ride(&mut self, id: u16, carrier: Option<u16>) {
        let p = &mut self.players[id as usize];
        if p.attached_to == carrier {
            return;
        }
        p.attached_to = carrier;
        self.events.push(match carrier {
            Some(carrier) => Event::Attached {
                player: id,
                carrier,
            },
            None => Event::Detached { player: id },
        });
    }

    /// Whether `id` may ride on `carrier`, as the host sees it (the rest of
    /// the rules were checked where the key was pressed).
    pub fn may_ride(&self, id: u16, carrier: u16) -> bool {
        let (Some(p), Some(c)) = (
            self.players.get(id as usize),
            self.players.get(carrier as usize),
        ) else {
            return false;
        };
        let limit = self.ships[c.kind.index()].weapons.turret_limit as usize;
        let aboard = self.turrets_of(carrier);
        id != carrier
            && !c.left
            && c.in_game
            && !c.is_dead()
            && !c.spectating
            && c.frequency == p.frequency
            && c.attached_to.is_none()
            && self.turrets_of(id).is_empty()
            && aboard.iter().filter(|&&t| t != id).count() < limit
    }

    /// Rider `id` is dropped (by his carrier's key).
    pub fn drop_rider(&mut self, id: u16) {
        self.detach(id);
    }

    /// Lay bricks for remote player `id`, who used one at pixel (`x`, `y`)
    /// facing `direction`.
    pub fn brick_for(&mut self, id: u16, x: i64, y: i64, direction: u8) {
        let i = id as usize;
        let was = self.players[i].ship;
        let ship = &mut self.players[i].ship;
        ship.x = x * UNITS_PER_PIXEL;
        ship.y = y * UNITS_PER_PIXEL;
        ship.rotation = i64::from(direction) * 1000;
        let count = self.drop_bricks(i);
        self.players[i].ship = was;
        self.events.push(Event::BricksDropped { player: id, count });
    }

    /// The host laid bricks.
    pub fn add_bricks(&mut self, frequency: u16, ticks: u32, tiles: &[(i64, i64)]) {
        for &(x, y) in tiles {
            // One still there has just run out for the host.
            self.map.bricks.retain(|b| (b.x, b.y) != (x, y));
            self.map.bricks.push(Brick {
                x,
                y,
                frequency,
                remaining_ticks: ticks,
            });
        }
    }

    /// The host's word on every flag. A flag that has just come to one of
    /// our own players starts his drop timer.
    pub fn set_flags(&mut self, flags: Vec<FlagState>) {
        self.flag_game.flags = flags;
        let time = self.arena.flags.flag_drop_delay.max(0) as u32;
        for i in 0..self.players.len() {
            let n = self.flag_game.carried_by(i as u16) as u16;
            let ship = &mut self.players[i].ship;
            if n > ship.flags {
                ship.flag_timer = time;
            } else if n == 0 {
                ship.flag_timer = 0;
            }
            ship.flags = n;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::TileMap;
    use crate::ship::Input;

    fn at(x: i64, y: i64) -> RemoteState {
        RemoteState {
            x,
            y,
            vx: 0,
            vy: 0,
            direction: 10,
            status: 0,
            flash: false,
            energy: Some(1000),
            bounty: 5,
            items: Some(Items::default()),
        }
    }

    /// Our ship (0) and somebody else's (1), who has just appeared.
    fn world(there: RemoteState) -> World {
        let mut w = World::new(TileMap::empty());
        w.add_player(ShipKind::Warbird, 0);
        let id = w.add_remote(ShipKind::Javelin, 1);
        assert_eq!(id, 1);
        w.step(&[]);
        assert!(!w.players[1].in_game, "not before his first position");
        w.move_remote(1, &there, 0);
        w
    }

    fn pixels(w: &World) -> (i64, i64) {
        let s = &w.players[1].ship;
        (s.x / UNITS_PER_PIXEL, s.y / UNITS_PER_PIXEL)
    }

    fn two(role: Role) -> World {
        let mut w = World::new(TileMap::empty());
        w.role = role;
        w.add_player(ShipKind::Warbird, 0);
        w.add_remote(ShipKind::Javelin, 1);
        w.step(&[]);
        w.players[0].ship.x = 8_200_000;
        w.players[0].ship.y = 8_200_000;
        w.move_remote(1, &there(8200, 8500), 0);
        w.step(&[]);
        w.sent.clear();
        w
    }

    fn there(x: i64, y: i64) -> RemoteState {
        RemoteState {
            flash: true,
            ..at(x, y)
        }
    }

    /// Straight up at our ship, 300 pixels away.
    fn bullet(w: &World) -> Shot {
        Shot {
            player: 1,
            kind: WeaponKind::Bullet(crate::weapon::BulletWeapon {
                level: 0,
                multi: false,
                link: None,
            }),
            x: 8200,
            y: 8500,
            vx: 0,
            vy: 0,
            direction: 0,
            harmless: false,
            tick: w.tick,
        }
    }

    #[test]
    fn a_shot_from_elsewhere_hurts_only_our_own_ship() {
        for age in [0, 20] {
            let mut w = two(Role::Member);
            let shot = bullet(&w);
            w.outside(|w| w.fire_remote(&shot, age));
            let mut hit = None;
            for t in age..300 {
                w.step(&[]);
                let fired = w
                    .events
                    .iter()
                    .any(|e| matches!(e, Event::Fired { player: 1, .. }));
                assert_eq!(fired, t == age, "heard once, in the next tick");
                if w.events
                    .iter()
                    .any(|e| matches!(e, Event::Damaged { player: 0, .. }))
                {
                    hit = Some(t);
                    break;
                }
            }
            // The same moment, however late we heard.
            assert!((70..160).contains(&hit.unwrap()), "age {age}: {hit:?}");
        }
        // Ours goes the other way: his ship isn't hurt here.
        let mut w = two(Role::Member);
        w.players[0].ship.rotation = 20_000;
        let fire = Input {
            bullet: true,
            ..Input::NONE
        };
        let mut hits = 0;
        for _ in 0..400 {
            w.step(&[fire]);
            hits += w
                .events
                .iter()
                .filter(|e| matches!(e, Event::Explosion(_)))
                .count();
            assert_eq!(w.players[1].ship.energy, 1_000_000);
        }
        assert!(hits > 0, "it bursts on him all the same");
        let shots = w.sent.iter().filter(|s| matches!(s, Sent::Shot(_))).count();
        assert!(shots > 1);
    }

    #[test]
    fn his_death_shows_and_only_the_host_decides_what_follows() {
        for role in [Role::Member, Role::Host] {
            let mut w = two(role);
            // Another one on the map, or the game would be won at once.
            let free = FlagState::OnMap {
                x: 9,
                y: 9,
                owner: None,
            };
            w.set_flags(vec![FlagState::Carried { player: 1 }, free]);
            let mut s = at(8210, 8500);
            s.vx = 100;
            w.outside(|w| w.died_remote(1, 0, &s, None));
            w.outside(|w| w.died_remote(1, 0, &s, None));
            w.step(&[]);
            let killed = Event::Killed {
                player: 1,
                killer: 0,
            };
            assert_eq!(w.events.iter().filter(|e| **e == killed).count(), 1);
            assert!(
                w.players[1].is_dead() && !w.sent.iter().any(|s| matches!(s, Sent::Died { .. }))
            );
            let host = role == Role::Host;
            assert_eq!(w.players[0].ship.flags, u16::from(host));
            assert_eq!(w.greens.list.len(), usize::from(host));
            // He stays away until his own computer says otherwise.
            for _ in 0..1000 {
                w.step(&[]);
            }
            assert!(!w.players[1].in_game);
            w.move_remote(1, &there(8000, 8000), 0);
            assert!(w.players[1].in_game && !w.players[1].is_dead());
        }
    }

    #[test]
    fn the_shot_that_killed_him_ends_on_him() {
        // A third one's shot, which misses him here.
        let third = 2;
        let fresh = || {
            let mut w = two(Role::Member);
            assert_eq!(w.add_remote(ShipKind::Warbird, 0), third);
            w.move_remote(third, &there(7000, 7000), 0);
            w
        };
        let shot = Shot {
            player: third,
            x: 8225,
            y: 8470,
            ..bullet(&fresh())
        };
        let hits = |w: &World| -> Vec<(i64, i64, Option<u16>)> {
            (w.events.iter())
                .filter_map(|e| match e {
                    Event::Explosion(e) => Some((e.x, e.y, e.hit_player)),
                    _ => None,
                })
                .collect()
        };
        let blow = |w: &World, tick: u32| Blow {
            owner: third,
            weapon: Class::Bullet,
            x: 8201,
            y: 8490,
            tick: w.tick.wrapping_add(tick),
        };
        let end = [(8_201_000, 8_490_000, Some(1))];
        // The shot flies here already.
        let mut a = fresh();
        a.outside(|w| w.fire_remote(&shot, 0));
        a.outside(|w| w.fire_remote(&Shot { x: 8300, ..shot }, 0));
        let b = blow(&a, 2);
        a.outside(|w| w.died_remote(1, third, &at(8200, 8500), Some(b)));
        a.step(&[]);
        assert_eq!(hits(&a), end);
        assert_eq!(a.weapons.list.len(), 1, "the other one flies on");
        assert!(a.players[1].is_dead());
        // It comes only after the death.
        let mut a = fresh();
        let b = blow(&a, 0);
        a.outside(|w| w.died_remote(1, third, &at(8200, 8500), Some(b)));
        a.step(&[]);
        assert!(hits(&a).is_empty());
        a.outside(|w| w.fire_remote(&shot, 1));
        a.step(&[]);
        assert_eq!(hits(&a), end);
        assert!(a.weapons.list.is_empty() && a.blows.is_empty());
        // It has hit a wall here already: it shows on him too, once.
        for (x, on_him) in [(8230, false), (8201, true)] {
            let mut a = fresh();
            let b = blow(&a, 0);
            a.outside(|w| {
                w.fire_remote(&shot, 0);
                let mut out = Vec::new();
                let hit = if on_him { 1 } else { third };
                w.weapons
                    .go_off(0, (x * 1000, 8_490_000), hit, &w.arena, &mut out);
                w.explode_all(&out);
            });
            a.step(&[]);
            let energy = a.players[0].ship.energy;
            a.outside(|w| w.died_remote(1, third, &at(8200, 8500), Some(b)));
            assert_eq!(a.players[0].ship.energy, energy, "a picture only");
            a.step(&[]);
            assert_eq!(hits(&a), if on_him { vec![] } else { end.to_vec() });
            assert!(a.blows.is_empty());
        }
        // Another shot of his is none of it.
        let mut a = fresh();
        let b = blow(&a, 50);
        a.outside(|w| w.fire_remote(&shot, 0));
        a.outside(|w| w.died_remote(1, third, &at(8200, 8500), Some(b)));
        a.step(&[]);
        assert!(hits(&a).is_empty() && a.weapons.list.len() == 1);
        // Nor is one that is somewhere else altogether.
        let mut a = fresh();
        let b = Blow {
            x: 8600,
            ..blow(&a, 0)
        };
        a.outside(|w| w.fire_remote(&shot, 0));
        a.outside(|w| w.died_remote(1, third, &at(8600, 8500), Some(b)));
        a.step(&[]);
        assert!(hits(&a).is_empty() && a.weapons.list.len() == 1);
        // The zone's own shots don't end on a player's word.
        let mut a = fresh();
        a.role = Role::Host;
        let b = blow(&a, 0);
        a.outside(|w| w.fire_remote(&shot, 0));
        a.outside(|w| w.died_remote(1, third, &at(8200, 8500), Some(b)));
        a.step(&[]);
        assert!(hits(&a).is_empty() && a.weapons.list.len() == 1);
    }

    #[test]
    fn a_death_says_what_did_it() {
        let mut w = two(Role::Member);
        w.players[0].ship.energy = 1000;
        let shot = bullet(&w);
        w.outside(|w| w.fire_remote(&shot, 0));
        let fired = w.tick;
        for _ in 0..300 {
            w.step(&[]);
        }
        let told = w.sent.iter().find_map(|s| match s {
            Sent::Died { blow, .. } => Some(*blow),
            _ => None,
        });
        let blow = told.expect("dead").expect("by a shot");
        assert_eq!((blow.owner, blow.weapon), (1, Class::Bullet));
        assert_eq!(blow.tick, fired);
        let s = &w.players[0].ship;
        let off = (blow.y - s.y / UNITS_PER_PIXEL).abs();
        assert!(off <= 20, "{off} pixels off");
    }

    #[test]
    fn our_own_death_is_told() {
        let mut w = two(Role::Member);
        w.kill(0, 1);
        assert_eq!(
            w.sent,
            [Sent::Died {
                player: 0,
                killer: 1,
                tick: w.tick,
                blow: None,
            }]
        );
        assert!(w.greens.list.is_empty());
    }

    #[test]
    fn bricks_are_laid_by_the_host_for_all() {
        let mut m = two(Role::Member);
        m.players[0].ship.bricks = 1;
        let brick = Input {
            brick: true,
            ..Input::NONE
        };
        m.step(&[brick]);
        assert!(m.sent.contains(&Sent::Brick { player: 0 }));
        assert!(m.map.bricks.is_empty() && m.players[0].ship.bricks == 0);

        let mut h = two(Role::Host);
        h.outside(|h| h.brick_for(1, 8200, 8500, 10));
        let Some(Sent::Bricks {
            player: 1,
            frequency: 1,
            ticks,
            tiles,
        }) = h.sent.last().cloned()
        else {
            panic!("{:?}", h.sent);
        };
        assert!(!tiles.is_empty());
        m.add_bricks(1, ticks, &tiles);
        m.add_bricks(1, ticks, &tiles);
        assert_eq!(m.map.bricks, h.map.bricks);
    }

    #[test]
    fn riding_goes_by_the_hosts_word() {
        let mut w = two(Role::Host);
        assert!(!w.may_ride(1, 0), "another team");
        w.set_remote(1, ShipKind::Javelin, 0, false, 0);
        w.move_remote(1, &there(8200, 8500), 0);
        for s in &mut w.ships {
            s.weapons.turret_limit = 1;
        }
        assert!(w.may_ride(1, 0) && !w.may_ride(0, 0) && !w.may_ride(0, 900));
        w.ride(1, Some(0));
        w.step(&[]);
        assert_eq!(w.players[1].ship.x, w.players[0].ship.x);
        let third = w.add_remote(ShipKind::Javelin, 0);
        assert!(!w.may_ride(third, 0), "full");
        w.kill(0, 0);
        assert_eq!(w.players[1].attached_to, None);
    }

    #[test]
    fn game_modes_ask_the_owner_to_move() {
        let mut w = two(Role::Host);
        w.ride(1, Some(0));
        w.warp_to_tile(1, 5, 6, true);
        // Where he is told to go counts at once.
        assert_eq!(pixels(&w), (5 * 16 + 8, 6 * 16 + 8));
        assert_eq!(w.players[1].attached_to, None);
        w.send_to_start(1, false);
        assert_eq!(pixels(&w), (5 * 16 + 8, 6 * 16 + 8));
        assert_eq!(
            w.sent,
            [
                Sent::Warp {
                    player: 1,
                    x: 5,
                    y: 6,
                    reset: true
                },
                Sent::ToStart {
                    player: 1,
                    reset: false
                }
            ]
        );
    }

    #[test]
    fn a_member_makes_nothing_shared_himself() {
        let mut w = two(Role::Member);
        let doors = w.map.doors_closed;
        for _ in 0..3000 {
            w.step(&[]);
        }
        assert!(w.greens.list.is_empty() && w.flag_game.flags.is_empty());
        assert_eq!(w.map.doors_closed, doors);
        w.set_flags(vec![FlagState::Carried { player: 0 }]);
        assert_eq!(w.players[0].ship.flags, 1);
        assert_eq!(
            w.players[0].ship.flag_timer,
            w.arena.flags.flag_drop_delay as u32
        );
    }

    #[test]
    fn flies_on_by_itself_and_bounces() {
        let mut s = at(8000, 8000);
        s.vx = 1000; // one pixel a tick
        let mut w = world(s);
        let keys = Input {
            forward: true,
            bullet: true,
            left: true,
            ..Input::NONE
        };
        for _ in 0..50 {
            w.step(&[Input::NONE, keys]);
        }
        assert_eq!(pixels(&w), (8050, 8000));
        assert_eq!(w.players[1].ship.direction(), 10, "our keys do nothing");
        assert!(w.weapons.list.is_empty());
        // A wall ahead.
        for y in 490..510 {
            w.map.set(507, y, 1);
        }
        for _ in 0..200 {
            w.step(&[]);
        }
        assert!(w.players[1].ship.vx < 0, "bounced off");
    }

    #[test]
    fn age_is_made_up_for_then_it_slides_or_jumps() {
        let mut w = world(at(8000, 8000));
        let mut s = at(8010, 8000);
        s.vx = 1000;
        // 15 ticks old: by now he is at 8025.
        w.move_remote(1, &s, 15);
        assert_eq!(pixels(&w), (8000, 8000), "no jerk");
        let mut last = 8000;
        for _ in 0..SLIDE_TICKS {
            w.step(&[]);
            let x = pixels(&w).0;
            assert!((1..=4).contains(&(x - last)), "smooth: {last} to {x}");
            last = x;
        }
        assert_eq!(last, 8025 + i64::from(SLIDE_TICKS));
        // 64 pixels off: there at once. So with a flash.
        w.move_remote(1, &at(last + 64, 8000), 0);
        assert_eq!(pixels(&w).0, last + 64);
        let mut s = at(last + 70, 8000);
        s.flash = true;
        w.move_remote(1, &s, 0);
        assert_eq!(pixels(&w).0, last + 70);
        w.step(&[]);
        assert!(w.players[1].flash_ticks > 0);
    }

    #[test]
    fn nothing_here_happens_to_him() {
        let mut w = world(at(8000, 8000));
        w.arena.weapons.exact_damage = true;
        // Fire at him from close by, bombs and bullets, and a repel.
        w.players[0].ship.x = 7900 * UNITS_PER_PIXEL;
        w.players[0].ship.y = 8000 * UNITS_PER_PIXEL;
        w.players[0].ship.rotation = 10_000;
        w.players[0].ship.repels = 2;
        let (mut hits, mut booms) = (0, 0);
        for t in 0..600 {
            w.step(&[Input {
                bullet: t % 40 < 20,
                bomb: t % 200 == 30,
                repel: t == 500,
                ..Input::NONE
            }]);
            w.players[0].ship.energy = w.players[0].ship.max_energy;
            for e in &w.events {
                match e {
                    Event::Explosion(e) if e.hit_player == Some(1) => {
                        booms += 1;
                        hits += usize::from(matches!(e.kind, WeaponKind::Bullet(_)));
                    }
                    Event::Damaged { player: 1, .. }
                    | Event::Killed { player: 1, .. }
                    | Event::Repelled { player: 1 }
                    | Event::Warped { player: 1 }
                    | Event::PrizeTaken { player: 1, .. } => panic!("{e:?}"),
                    _ => {}
                }
            }
        }
        assert!(hits > 3 && booms > hits - 1, "shots do explode on him");
        let s = &w.players[1].ship;
        assert_eq!(
            (pixels(&w), s.energy, s.bounty),
            ((8000, 8000), 1_000_000, 5)
        );
    }

    #[test]
    fn wormholes_and_greens_are_his_own_business() {
        let mut w = world(at(8008, 8008));
        w.map.set(500, 500, crate::map::TILE_WORMHOLE);
        w.greens.list.push(crate::greens::Green {
            x: 500,
            y: 500,
            px: 0,
            py: 0,
            prize_id: 1,
            remaining_ticks: 100,
            age_ticks: 0,
        });
        w.step(&[]);
        assert_eq!(pixels(&w), (8008, 8008));
        assert_eq!(w.greens.list.len(), 1);
    }

    #[test]
    fn changes_ship_team_and_watches() {
        let mut w = world(at(8000, 8000));
        w.set_remote(1, ShipKind::Shark, 7, false, 0);
        w.step(&[]);
        let p = w.players[1];
        assert_eq!(
            (p.kind, p.frequency, p.in_game),
            (ShipKind::Shark, 7, false)
        );
        w.move_remote(1, &at(100, 100), 0);
        assert!(w.players[1].in_game);
        w.set_remote(1, ShipKind::Shark, 8025, true, 0);
        w.move_remote(1, &at(200, 100), 0);
        assert!(!w.players[1].in_game && w.players[1].spectating);
        w.set_remote(1, ShipKind::Shark, 1, false, 0);
        assert_eq!(w.players[1].frequency, 1);
        // Leaving frees the place, and the next one there is our own kind.
        w.remove_player(1);
        assert_eq!(w.add_player(ShipKind::Lancaster, 0), 1);
        assert!(w.players[1].remote.is_none());
    }
}
