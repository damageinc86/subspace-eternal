//! The right item at the right moment, on top of `tactics::combat_items`.

use crate::warzone_dodge::Way;
use crate::warzone_fight::Fight;
use crate::warzone_team::Role;
use crate::warzone_tree::{alive, position};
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
}
