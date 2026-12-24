//! The right item at the right moment, on top of `tactics::combat_items`.

use crate::warzone_dodge::Way;
use crate::warzone_fight::Fight;
use crate::warzone_live::in_spawn_zone;
use crate::warzone_sense::Picture;
use crate::warzone_team::Role;
use crate::warzone_tree::{alive, position};
use crate::zero::math::{v2, Vector2f};
use sim::ship::{flags, Input};
use sim::world::World;
use sim::UNITS_PER_TILE;

pub fn use_items(
    world: &World,
    me: u16,
    role: Option<Role>,
    fight: &Fight,
    way: &Way,
    keys: &mut Input,
) {
    let p = &world.players[me as usize];
    let sh = &p.ship;
    if sh.safe {
        return;
    }
    // Hit whatever he does, and hard: push it all away.
    if sh.repels > 0 && sh.repel_cooldown == 0 && way.danger.hurt >= 0.5 && way.danger.first <= 28 {
        keys.repel = true;
        keys.burst = false;
        return;
    }
    if p.attached_to.is_some() {
        return;
    }
    let here = position(p);
    let enemy = fight.enemy.map(|id| &world.players[id as usize]);
    let gap = enemy.map(|q| position(q).distance(here));
    let guarding = matches!(
        role,
        Some(Role::Defend(_) | Role::Line(_) | Role::Deposit(_) | Role::FallBack(_))
    );
    let energy = sh.energy as f32 / sh.max_energy.max(1) as f32;
    // A brick across the corridor: our own shots and ships pass it.
    if sh.bricks > 0
        && sh.item_cooldown == 0
        && guarding
        && gap.is_some_and(|d| (9.0..26.0).contains(&d))
        && corridor(world, me)
        && !world
            .map
            .bricks
            .iter()
            .any(|b| (b.x as f32 - here.x).abs() < 14.0 && (b.y as f32 - here.y).abs() < 14.0)
    {
        keys.brick = true;
        return;
    }
    // Hard pressed: something else for him to shoot at.
    if sh.decoys > 0 && sh.item_cooldown == 0 && energy < 0.45 && gap.is_some_and(|d| d < 30.0) {
        keys.decoy = true;
    }
    // Multifire close in or against several, single shots at range.
    if sh.capability & flags::MULTIFIRE != 0 && world.tick % 40 == u32::from(me) % 40 {
        let several = world
            .players
            .iter()
            .filter(|q| alive(q) && q.frequency != p.frequency && position(q).distance(here) < 25.0)
            .count()
            >= 2;
        let want = gap.is_some_and(|d| d < 13.0) || (several && energy > 0.6);
        if want != sh.multifire && (want || energy < 0.6 || gap.is_some_and(|d| d > 18.0)) {
            keys.multifire = true;
        }
    }
}

/// What the team planner knows that matters to a pilot's gear.
#[derive(Clone, Copy, Debug, Default)]
pub struct Situation {
    /// Our flag room.
    pub home: Option<Vector2f>,
    /// How far he is from it (tiles of corridor), when in that base.
    pub left: Option<f32>,
    /// He is the one to keep antiwarp up.
    pub antiwarp: bool,
    /// Enemies are at our flag room, and too few of us.
    pub raided: bool,
    /// After their flags, alone and cloaked: no shooting, no fights.
    pub sneak: bool,
    /// Lay a mine there.
    pub mine_at: Option<(i64, i64)>,
    /// Just back from the dead: greens first.
    pub green_up: bool,
    /// He should be elsewhere: warp out to the start.
    pub leave: bool,
    /// A portal is worth laying here.
    pub lay_portal: bool,
}

/// Cloak, stealth, X-radar, antiwarp and portals (owner, 2026-12-23).
#[derive(Clone, Copy, Debug, Default)]
pub struct Kit {
    /// The last switch thrown.
    switched: Option<u32>,
    /// Shot at though hidden: they see him. Not again before.
    seen_through: Option<u32>,
}

/// Switches are thrown this far apart (ticks).
const SWITCH: u32 = 30;

impl Kit {
    #[allow(clippy::too_many_arguments)]
    pub fn use_gear(
        &mut self,
        world: &World,
        me: u16,
        role: Option<Role>,
        fight: &Fight,
        picture: &Picture,
        situation: &Situation,
        keys: &mut Input,
    ) {
        let tick = world.tick;
        let p = &world.players[me as usize];
        let sh = &p.ship;
        if sh.safe || p.attached_to.is_some() {
            return;
        }
        let here = position(p);
        let energy = sh.energy as f32 / sh.max_energy.max(1) as f32;
        let gap = fight
            .enemy
            .map(|id| position(&world.players[id as usize]).distance(here));
        let quiet = in_spawn_zone(here);
        self.portals(world, me, picture, situation, energy, gap, keys);
        run_for_it(world, me, role, picture, energy, keys);
        if situation
            .mine_at
            .is_some_and(|(x, y)| here.distance(v2(x as f32 + 0.5, y as f32 + 0.5)) <= 3.0)
            && sh.bomb_cooldown == 0
        {
            keys.mine = true;
        }
        // Hidden and not found out: straight on, without a shot.
        if situation.sneak
            && hidden_well(sh)
            && self.seen_through.is_none_or(|t| tick.wrapping_sub(t) > 300)
        {
            keys.bullet = false;
            keys.bomb = false;
            keys.thor = false;
            keys.burst = false;
            keys.mine = false;
        }
        if self.switched.is_some_and(|t| tick.wrapping_sub(t) < SWITCH) {
            return;
        }
        let has = |f: u8| sh.capability & f != 0;
        let on = |f: u8| sh.status & f != 0;
        let hidden = on(flags::CLOAK) || on(flags::STEALTH);
        if hidden && picture.shelled_by(me, 50).is_some() {
            self.seen_through = Some(tick);
        }
        let seen_through = self
            .seen_through
            .is_some_and(|t| tick.wrapping_sub(t) < 2000);
        // Unseen on the way in, and in wait on a post. Carriers only off
        // the radar: they don't stop to ambush anybody.
        let sneaking = matches!(
            role,
            Some(
                Role::AssaultMouth(..)
                    | Role::Assault(..)
                    | Role::Anchor(..)
                    | Role::Stage(_)
                    | Role::Line(_)
                    | Role::Intercept(_)
                    | Role::EnterBase(_)
            )
        ) && !seen_through
            && !quiet
            // Warping out takes every bit of his energy.
            && !situation.leave
            && (situation.sneak || gap.is_none_or(|d| d > 30.0));
        // Costly things go off sooner than they come on.
        let enough = |f: u8, start: f32, stop: f32| energy >= if on(f) { stop } else { start };
        let w = &world.ships[p.kind.index()].weapons;
        let want = [
            (
                flags::XRADAR,
                w.xradar_energy == 0
                    || (enough(flags::XRADAR, 0.6, 0.3)
                        && picture.sight.lost_near(p.frequency, here, 50.0)),
            ),
            (
                flags::ANTIWARP,
                situation.antiwarp
                    && !quiet
                    && !situation.leave
                    && enough(flags::ANTIWARP, 0.55, 0.3),
            ),
            (
                flags::STEALTH,
                sneaking && enough(flags::STEALTH, 0.8, 0.45),
            ),
            (
                flags::CLOAK,
                sneaking && sh.flags == 0 && enough(flags::CLOAK, 0.8, 0.45),
            ),
        ];
        for (f, want) in want {
            if !has(f) || want == on(f) {
                continue;
            }
            match f {
                flags::XRADAR => keys.xradar = true,
                flags::ANTIWARP => keys.antiwarp = true,
                flags::STEALTH => keys.stealth = true,
                _ => keys.cloak = true,
            }
            self.switched = Some(tick);
            return;
        }
    }

    /// Lay a portal where a way back is worth having, and take it: home when
    /// the base is raided or with flags in hand, away when nearly dead.
    #[allow(clippy::too_many_arguments)]
    fn portals(
        &self,
        world: &World,
        me: u16,
        picture: &Picture,
        situation: &Situation,
        energy: f32,
        gap: Option<f32>,
        keys: &mut Input,
    ) {
        let sh = &world.players[me as usize].ship;
        let here = position(&world.players[me as usize]);
        if in_spawn_zone(here) || sh.item_cooldown > 0 || world.antiwarped(me as usize) {
            return;
        }
        let Some((x, y)) = sh.portal else {
            if situation.leave && gap.is_none() && sh.is_max_energy() {
                keys.warp = true;
                return;
            }
            if sh.portals > 0 && situation.lay_portal && gap.is_none() {
                keys.portal = true;
            }
            return;
        };
        // (With a portal set, warping goes there: the first press uses it up,
        // the next one leads out.)
        if situation.leave && !situation.raided && gap.is_none() && sh.is_max_energy() {
            keys.warp = true;
            return;
        }
        let tile = UNITS_PER_TILE as f32;
        let there = v2(x as f32 / tile, y as f32 / tile);
        let far = there.distance(here);
        let at_home = situation.home.is_some_and(|h| there.distance(h) <= 35.0);
        // As far by the corridor, if he is in the base.
        let away = situation.left.map_or(far, |d| d.max(far));
        let dying = energy < 0.22
            && far > 30.0
            && gap.is_some_and(|d| d < 22.0)
            && picture.shelled_by(me, 200).is_some();
        if (at_home && away > 90.0 && (situation.raided || sh.flags > 0)) || dying {
            keys.warp = true;
        }
    }
}

fn hidden_well(sh: &sim::ship::Ship) -> bool {
    sh.status & flags::CLOAK != 0
}

/// Rockets, for getting away with flags in the open or catching who does;
/// and a decoy to run after, when he can go off the radar himself.
fn run_for_it(
    world: &World,
    me: u16,
    role: Option<Role>,
    picture: &Picture,
    energy: f32,
    keys: &mut Input,
) {
    let p = &world.players[me as usize];
    let sh = &p.ship;
    if sh.item_cooldown > 0 || (sh.rockets == 0 && sh.decoys == 0) || sh.rocket_ticks > 0 {
        return;
    }
    let here = position(p);
    let quarry = match role {
        Some(Role::Intercept(id)) => world
            .players
            .get(id as usize)
            .filter(|q| alive(q) && q.ship.flags > 0 && picture.sight.sees(p.frequency, id))
            .map(|q| position(q).distance(here)),
        _ => None,
    };
    let chased = sh.flags > 0
        && matches!(role, Some(Role::EnterBase(_) | Role::Rejoin(..)))
        && world.players.iter().any(|q| {
            alive(q)
                && q.frequency != p.frequency
                && picture.sight.sees(p.frequency, q.id)
                && position(q).distance(here) < 40.0
        });
    if !chased && !quarry.is_some_and(|d| (25.0..70.0).contains(&d)) {
        return;
    }
    // Going fast the way he looks, with nothing in the way.
    let speed = v2(sh.vx as f32, sh.vy as f32);
    let fast = speed.length();
    if sh.rockets > 0 && fast > 800.0 && energy > 0.3 {
        let Some(m) = crate::zero::steering::Me::read(world, me) else {
            return;
        };
        let look = m.heading;
        let ahead = here + look * 38.0;
        let px = |v: Vector2f| ((v.x * 16.0) as i64, (v.y * 16.0) as i64);
        if speed.dot(look) > fast * 0.92
            && crate::reach::ship_line_clear(&world.map, px(here), px(ahead), 18)
        {
            keys.rocket = true;
            return;
        }
    }
    if chased && sh.decoys > 0 && sh.capability & flags::STEALTH != 0 {
        keys.decoy = true;
    }
}

/// Walls near on two opposite sides, the other two ways open.
fn corridor(world: &World, me: u16) -> bool {
    let s = &world.players[me as usize].ship;
    let (x, y) = (s.x / UNITS_PER_TILE, s.y / UNITS_PER_TILE);
    let wall = |dx: i64, dy: i64| (1..=6).any(|k| world.map.is_solid(x + dx * k, y + dy * k));
    let (across, down) = (wall(1, 0) && wall(-1, 0), wall(0, 1) && wall(0, -1));
    across != down
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::warzone_nav::testkit::world;
    use crate::warzone_sense::Danger;
    use sim::settings::ShipKind::*;

    #[test]
    fn a_repel_is_kept_for_what_cannot_be_dodged() {
        let mut w = world(&[(Warbird, 0, (112, 111)), (Warbird, 1, (130, 111))]);
        w.players[0].ship.repels = 1;
        let use_ = |hurt: f32| {
            let way = Way {
                danger: Danger { hurt, first: 16 },
                ..Way::default()
            };
            let mut keys = Input::NONE;
            use_items(&w, 0, None, &Fight::default(), &way, &mut keys);
            keys.repel
        };
        assert!(use_(0.8) && !use_(0.2));
    }

    #[test]
    fn a_guard_bricks_the_corridor_in_front_of_an_attacker() {
        let mut w = world(&[(Warbird, 0, (112, 111)), (Warbird, 1, (130, 111))]);
        w.players[0].ship.bricks = 1;
        let fight = Fight {
            enemy: Some(1),
            ..Fight::default()
        };
        let mut keys = Input::NONE;
        let post = Some(Role::Line((112, 111)));
        use_items(&w, 0, post, &fight, &Way::default(), &mut keys);
        assert!(keys.brick);
        // An attacker keeps his.
        let mut keys = Input::NONE;
        let attack = Some(Role::Assault((148, 146), (106, 111)));
        use_items(&w, 0, attack, &fight, &Way::default(), &mut keys);
        assert!(!keys.brick);
    }

    fn gear(w: &World, role: Role, s: &Situation) -> Input {
        let mut pic = Picture::default();
        pic.refresh(w);
        let mut keys = Input::NONE;
        Kit::default().use_gear(w, 0, Some(role), &Fight::default(), &pic, s, &mut keys);
        keys
    }

    #[test]
    fn an_attacker_sneaks_in_but_not_by_the_start_area() {
        let mut w = world(&[(Spider, 0, (112, 111)), (Warbird, 1, (512, 512))]);
        w.players[0].ship.capability = flags::CLOAK;
        let role = Role::Assault((148, 146), (106, 111));
        assert!(gear(&w, role, &Situation::default()).cloak);
        w.players[0].ship.energy = w.players[0].ship.max_energy / 2;
        assert!(!gear(&w, role, &Situation::default()).cloak, "too dear now");
        let mut w = world(&[(Spider, 0, (518, 512)), (Warbird, 1, (112, 111))]);
        w.players[0].ship.capability = flags::CLOAK | flags::ANTIWARP;
        let s = Situation {
            antiwarp: true,
            ..Situation::default()
        };
        let keys = gear(&w, role, &s);
        assert!(!keys.cloak && !keys.antiwarp);
    }

    #[test]
    fn who_wants_to_warp_out_drops_his_cloak_first() {
        // They sat in their base cloaked, at 99 % energy, for a minute.
        let mut w = world(&[(Spider, 0, (112, 111)), (Warbird, 1, (512, 512))]);
        w.players[0].ship.capability = flags::CLOAK;
        w.players[0].ship.status = flags::CLOAK;
        let role = Role::Stage((60, 111));
        let s = Situation {
            leave: true,
            ..Situation::default()
        };
        w.players[0].ship.energy = w.players[0].ship.max_energy - 1;
        let keys = gear(&w, role, &s);
        assert!(keys.cloak && !keys.warp);
        w.players[0].ship.status = 0;
        w.players[0].ship.energy = w.players[0].ship.max_energy;
        let keys = gear(&w, role, &s);
        assert!(keys.warp && !keys.cloak);
    }

    #[test]
    fn portals_bring_flags_home_and_help_to_a_raided_base() {
        let mut w = world(&[(Spider, 0, (112, 111)), (Warbird, 1, (512, 512))]);
        let role = Role::Intercept(1);
        w.players[0].ship.portals = 1;
        let mut s = Situation {
            lay_portal: true,
            home: Some(v2(300.0, 300.0)),
            ..Situation::default()
        };
        assert!(gear(&w, role, &s).portal);
        w.players[0].ship.portal = Some((300 * UNITS_PER_TILE, 300 * UNITS_PER_TILE));
        assert!(!gear(&w, role, &s).warp, "no need");
        s.raided = true;
        assert!(gear(&w, role, &s).warp);
        s.raided = false;
        w.players[0].ship.flags = 1;
        assert!(gear(&w, role, &s).warp);
        // Not against an enemy's antiwarp.
        crate::warzone_nav::testkit::place(&mut w, 1, (120, 111));
        w.players[1].ship.status |= flags::ANTIWARP;
        assert!(!gear(&w, role, &s).warp);
    }

    #[test]
    fn one_pilot_keeps_antiwarp_up() {
        let mut w = world(&[(Spider, 0, (112, 111)), (Warbird, 1, (512, 512))]);
        w.players[0].ship.capability = flags::ANTIWARP;
        let role = Role::Line((112, 111));
        assert!(!gear(&w, role, &Situation::default()).antiwarp);
        let s = Situation {
            antiwarp: true,
            ..Situation::default()
        };
        assert!(gear(&w, role, &s).antiwarp);
    }
}
