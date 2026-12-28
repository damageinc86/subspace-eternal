//! Playing alone must not change because other computers can join (LAN play,
//! owner 2026-12-23): eight ships at the keys of a random number generator,
//! for two minutes, end up exactly where they did before.

use sim::map::TileMap;
use sim::settings::ShipKind;
use sim::ship::Input;
use sim::world::World;

/// FNV-1a: the same on every computer and compiler.
struct Hash(u64);

impl Hash {
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = (self.0 ^ u64::from(b)).wrapping_mul(0x100_0000_01b3);
        }
    }
}

fn play() -> (u64, usize, usize) {
    let map = TileMap::from_lvl(include_bytes!("../../../testdata/svs/svs.lvl")).unwrap();
    // With Continuum's square walls, as when this was recorded.
    let map = map.with_square_walls();
    let mut w = World::new(map);
    w.apply_cfg(&sim::cfg::Cfg::parse(include_str!(
        "../../../assets/ships/svs.conf"
    )));
    // Not in the game yet when this was recorded.
    w.arena.bounty_increase_for_kill = 0;
    w.greens.set_seed(12345);
    w.doors.reseed(777, 0);
    for i in 0..8usize {
        w.add_player(ShipKind::ALL[i], (i % 2) as u16);
    }
    let mut r = 0x9E37_79B9_7F4A_7C15u64;
    let mut next = move || {
        r ^= r << 13;
        r ^= r >> 7;
        r ^= r << 17;
        r >> 16
    };
    let mut held = [Input::NONE; 8];
    let mut hash = Hash(0xcbf2_9ce4_8422_2325);
    let (mut kills, mut events) = (0, 0);
    for t in 0..12_000u32 {
        for (i, h) in held.iter_mut().enumerate() {
            if (t as usize + i * 3).is_multiple_of(25) {
                let n = next();
                let b = |bit: u32| n >> bit & 1 == 1;
                *h = Input {
                    forward: b(0) || b(1),
                    backward: !b(0) && !b(1),
                    left: b(2) && !b(3),
                    right: b(3) && !b(2),
                    afterburner: b(4) && b(5),
                    bullet: b(6),
                    bomb: b(7) && b(8),
                    mine: b(9) && b(10) && b(11),
                    ..Input::NONE
                };
            }
        }
        let mut keys = held;
        if t % 50 == 0 {
            let n = next();
            let k = &mut keys[(n % 8) as usize];
            match n >> 8 & 15 {
                0 => k.repel = true,
                1 => k.burst = true,
                2 => k.thor = true,
                3 => k.decoy = true,
                4 => k.brick = true,
                5 => k.rocket = true,
                6 => k.portal = true,
                7 => k.warp = true,
                8 => k.multifire = true,
                9 => k.stealth = true,
                10 => k.cloak = true,
                11 => k.xradar = true,
                12 => k.antiwarp = true,
                13 => k.attach = Some((n >> 16 & 7) as u16),
                _ => {}
            }
        }
        // Keep them close enough to fight.
        if t % 1500 == 10 {
            for id in 0..8 {
                w.warp_to_tile(id, 500 + i64::from(id) * 3, 520, false);
            }
        }
        w.step(&keys);
        for p in &w.players {
            // The 0 is the points, which nobody had when this was recorded
            // (kill points came on 2026-12-24).
            hash.write(
                format!(
                    "{:?}{}0{}{}{}",
                    p.ship, p.frequency, p.in_game, p.enter_delay, p.flash_ticks
                )
                .as_bytes(),
            );
        }
        for x in &w.weapons.list {
            hash.write(format!("{x:?}").as_bytes());
        }
        for e in &w.events {
            // (Written before damage named its weapon.)
            let mut text = format!("{e:?}");
            if let Some(at) = text
                .find(", weapon: ")
                .filter(|_| text.starts_with("Damaged"))
            {
                text.replace_range(at.., " }");
            }
            hash.write(text.as_bytes());
            events += 1;
            kills += usize::from(matches!(e, sim::world::Event::Killed { .. }));
        }
    }
    (hash.0, kills, events)
}

#[test]
fn playing_alone_is_exactly_as_it_was() {
    let (hash, kills, events) = play();
    assert_eq!((kills, events, hash), (29, 2731, 4194515823291874969));
}
