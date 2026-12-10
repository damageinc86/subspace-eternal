//! Players in map regions (ASSS `core/game.c` `update_regions`,
//! `funky/autowarp.c`): which regions each ship is in, checked every
//! `Misc:RegionCheckInterval` ticks, and the region settings in force on it.

/// One player's regions and the region settings acting on him.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlayerRegions {
    /// Regions he is in (indices into the map's regions), ascending.
    pub inside: Vec<u16>,
    /// In a no-antiwarp region: his antiwarp stops nobody.
    pub no_antiwarp: bool,
    /// In a no-weapons region: what he fires hits nobody.
    pub no_weapons: bool,
    /// In a no-receive-antiwarp region: others' antiwarp doesn't stop him.
    pub no_recv_antiwarp: bool,
    /// His last four stays in no-receive-weapons regions, as (start tick,
    /// end tick); the end is `u32::MAX` while he is still inside. Weapons
    /// fired during a stay never hit him (ASSS decides when a weapon is
    /// fired).
    pub no_recv_weapons: [(u32, u32); 4],
}

impl PlayerRegions {
    /// Whether a weapon fired at `tick` can't hit him.
    pub fn shielded_at(&self, tick: u32) -> bool {
        self.no_recv_weapons
            .iter()
            .any(|&(start, end)| start <= tick && tick < end)
    }

    /// Whether a no-receive-weapons stay is open.
    pub fn shielded_now(&self) -> bool {
        self.no_recv_weapons.iter().any(|&(_, end)| end == u32::MAX)
    }

    /// Open or close the no-receive-weapons stay at `tick`.
    pub fn set_shielded(&mut self, on: bool, tick: u32) {
        if on == self.shielded_now() {
            return;
        }
        if on {
            self.no_recv_weapons.rotate_right(1);
            self.no_recv_weapons[0] = (tick, u32::MAX);
        } else if let Some(s) = self
            .no_recv_weapons
            .iter_mut()
            .find(|(_, end)| *end == u32::MAX)
        {
            s.1 = tick;
        }
    }
}

/// One Warbird on freq 0 at tile (600, 600), in an empty map with
/// these regions (tests here and in `world`).
#[cfg(test)]
pub(crate) fn world_with(regions: Vec<crate::elvl::Region>) -> crate::world::World {
    use crate::elvl::Elvl;
    use crate::map::TileMap;
    use crate::settings::ShipKind;
    use crate::ship::Input;
    use crate::world::World;
    let mut map = TileMap::empty();
    map.elvl = std::sync::Arc::new(Elvl {
        regions,
        ..Elvl::default()
    });
    let mut w = World::new(map);
    w.add_player(ShipKind::Warbird, 0);
    w.step(&[Input::NONE]);
    w.warp_to_tile(0, 600, 600, false);
    w
}

#[cfg(test)]
mod tests {
    use super::world_with;
    use crate::cfg::Cfg;
    use crate::elvl::{AutoWarp, Region};
    use crate::settings::ArenaSettings;
    use crate::ship::Input;
    use crate::world::{Event, World};
    use crate::UNITS_PER_TILE;

    fn tile(w: &World, id: usize) -> (i64, i64) {
        let s = &w.players[id].ship;
        (s.x / UNITS_PER_TILE, s.y / UNITS_PER_TILE)
    }

    fn entered(w: &World) -> Vec<u16> {
        w.events
            .iter()
            .filter_map(|e| match e {
                Event::RegionEntered { region, .. } => Some(*region),
                _ => None,
            })
            .collect()
    }

    fn left(w: &World) -> Vec<u16> {
        w.events
            .iter()
            .filter_map(|e| match e {
                Event::RegionLeft { region, .. } => Some(*region),
                _ => None,
            })
            .collect()
    }

    /// Step until the tick is a multiple of the check interval; returns
    /// how many steps it took.
    fn step_to_check(w: &mut World) -> u32 {
        let mut n = 0;
        loop {
            w.step(&[Input::NONE]);
            n += 1;
            if w.tick.is_multiple_of(w.arena.region_check_interval) {
                return n;
            }
            assert!(entered(w).is_empty(), "entered before the check");
        }
    }

    #[test]
    fn entering_is_seen_only_on_the_interval() {
        let mut w = world_with(vec![Region::rect("A", 590, 590, 610, 610)]);
        assert_eq!(w.arena.region_check_interval, 100);
        step_to_check(&mut w);
        assert_eq!(entered(&w), vec![0]);
        assert_eq!(w.regions[0].inside, vec![0]);
        // Staying inside: no more events.
        step_to_check(&mut w);
        assert!(entered(&w).is_empty() && left(&w).is_empty());
    }

    #[test]
    fn leaving_gives_region_left() {
        let mut w = world_with(vec![Region::rect("A", 590, 590, 610, 610)]);
        step_to_check(&mut w);
        w.warp_to_tile(0, 700, 700, false);
        step_to_check(&mut w);
        assert_eq!(left(&w), vec![0]);
        assert!(w.regions[0].inside.is_empty());
    }

    #[test]
    fn dying_spectating_or_leaving_clears_regions() {
        let mut r = Region::rect("A", 590, 590, 610, 610);
        r.no_weapons = true;
        for how in 0..3 {
            let mut w = world_with(vec![r.clone()]);
            step_to_check(&mut w);
            assert!(w.regions[0].no_weapons);
            w.events.clear();
            match how {
                0 => w.kill(0, 0),
                1 => w.spectate(0, true),
                _ => w.remove_player(0),
            }
            assert_eq!(left(&w), vec![0], "case {how}");
            assert!(w.regions[0].inside.is_empty() && !w.regions[0].no_weapons);
        }
    }

    #[test]
    fn autowarp_moves_the_ship() {
        let mut r = Region::rect("A", 590, 590, 610, 610);
        r.autowarp = Some(AutoWarp {
            x: 100,
            y: -1,
            arena: None,
        });
        let mut w = world_with(vec![r]);
        step_to_check(&mut w);
        assert_eq!(tile(&w, 0), (100, 600));
        assert!(w
            .events
            .iter()
            .any(|e| matches!(e, Event::Warped { player: 0 })));
    }

    #[test]
    fn autowarp_off_the_map_is_clamped() {
        let mut r = Region::rect("A", 590, 590, 610, 610);
        r.autowarp = Some(AutoWarp {
            x: 5000,
            y: 20,
            arena: None,
        });
        let mut w = world_with(vec![r]);
        step_to_check(&mut w);
        assert_eq!(tile(&w, 0), (1023, 20));
    }

    #[test]
    fn autowarp_to_an_arena_is_an_event() {
        let mut r = Region::rect("A", 590, 590, 610, 610);
        r.autowarp = Some(AutoWarp {
            x: 3,
            y: -1,
            arena: Some("duel".into()),
        });
        let mut w = world_with(vec![r]);
        step_to_check(&mut w);
        assert!(w.events.contains(&Event::ArenaWarp {
            player: 0,
            arena: "duel".into(),
            x: 3,
            y: -1
        }));
        assert!(!w.events.iter().any(|e| matches!(e, Event::Warped { .. })));
        assert_eq!(tile(&w, 0), (600, 600));
    }

    #[test]
    fn interval_comes_from_misc() {
        let read = |t: &str| ArenaSettings::from_cfg(&Cfg::parse(t)).region_check_interval;
        assert_eq!(read("[Misc]\nRegionCheckInterval=10\n"), 10);
        assert_eq!(read(""), 100);
        assert_eq!(read("[Misc]\nRegionCheckInterval=0\n"), 1);
        assert_eq!(ArenaSettings::svs().region_check_interval, 100);
    }

    #[test]
    fn shield_spans() {
        let mut p = super::PlayerRegions::default();
        p.set_shielded(true, 10);
        assert!(p.shielded_at(10) && p.shielded_at(5000) && !p.shielded_at(9));
        p.set_shielded(false, 50);
        assert!(p.shielded_at(49) && !p.shielded_at(50));
        p.set_shielded(true, 80);
        assert!(p.shielded_at(20) && p.shielded_at(90) && !p.shielded_at(60));
    }
}
