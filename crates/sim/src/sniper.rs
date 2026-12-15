//! Historical offline Sniper mechanics, opt-in through [Sniper] Enabled=1.
//! The seed and interleaving with other original RNG calls are not recovered.
#[derive(Clone, Copy, Debug)]
pub struct SniperRng(pub u32);
impl SniperRng {
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(214013).wrapping_add(2531011);
        (self.0 >> 16) & 0x7fff
    }
    /// Weapon levels are zero-based in Eternal.
    pub fn bullet_damage(&mut self, level: u8, modulus: i32) -> i64 {
        let modulus = modulus.max(1) as u64;
        ((self.next() as u64 * 1000) % modulus) as i64 * (i64::from(level) + 1)
    }
}
/// The exact 16-case damage-loss table at 0x414fe8 in the May 1996 EXE.
/// Uses shared baseline floors, not the ship's higher starting stats.
/// Return the original notice only if an upgrade actually changed.
pub fn downgrade(
    ship: &mut crate::ship::Ship,
    choice: u32,
    s: &crate::settings::ShipSettings,
) -> Option<&'static str> {
    use crate::ship::flags;
    fn lower<T: Copy + Ord>(v: &mut T, floor: T, next: T) -> bool {
        if *v <= floor {
            return false;
        }
        *v = next.max(floor);
        true
    }
    fn remove(ship: &mut crate::ship::Ship, flag: u8) -> bool {
        if ship.capability & flag == 0 {
            return false;
        }
        ship.capability &= !flag;
        if matches!(
            flag,
            flags::STEALTH | flags::CLOAK | flags::XRADAR | flags::GHOST
        ) {
            ship.status &= !flag;
        }
        true
    }
    let w = &s.weapons;
    let (changed, message) = match choice {
        0 => {
            let n = ship.recharge.saturating_sub(u32::from(s.upgrade_recharge));
            (lower(&mut ship.recharge, 166, n), "Charge rate decreased.")
        }
        1 => {
            let n = ship
                .max_energy
                .saturating_sub(u32::from(s.upgrade_energy) * 1000);
            (
                lower(&mut ship.max_energy, 1000000, n),
                "Maximum energy level decreased.",
            )
        }
        2 => {
            let n = ship.rotation_rate.saturating_sub(s.upgrade_rotation);
            (
                lower(&mut ship.rotation_rate, 160, n),
                "Rotation speed decreased.",
            )
        }
        3 => (remove(ship, flags::STEALTH), "Stealth lost."),
        4 => (remove(ship, flags::CLOAK), "Cloak lost."),
        5 => (remove(ship, flags::XRADAR), "X-Radar lost."),
        6 => {
            let n = ship.guns.saturating_sub(1);
            (lower(&mut ship.guns, 1, n), "Guns downgraded.")
        }
        7 => {
            let n = ship.bombs.saturating_sub(1);
            (lower(&mut ship.bombs, 0, n), "Bombs downgraded.")
        }
        8 => (
            remove(ship, flags::BOUNCING_BULLETS),
            "Bouncing bullets lost.",
        ),
        9 => {
            let lost = remove(ship, flags::MULTIFIRE);
            if lost {
                ship.multifire = false;
            }
            (lost, "MultiFire lost.")
        }
        10 => {
            let n = ship.thrust.saturating_sub(s.upgrade_thrust);
            (lower(&mut ship.thrust, 10, n), "Thrusters downgraded.")
        }
        11 => {
            let n = ship.speed.saturating_sub(s.upgrade_speed);
            (lower(&mut ship.speed, 2000, n), "Top speed reduced.")
        }
        12 => (remove(ship, flags::PROXIMITY), "Proximity bombs lost."),
        13 => {
            let n = ship.shrapnel.saturating_sub(w.shrapnel_rate);
            (lower(&mut ship.shrapnel, 0, n), "Shrapnel reduced.")
        }
        14 => (remove(ship, flags::GHOST), "Ghosting lost."),
        15 => {
            let n = ship.repels.saturating_sub(1);
            (lower(&mut ship.repels, 0, n), "Repeller lost.")
        }
        _ => return None,
    };
    if changed {
        ship.bounty = ship.bounty.saturating_sub(1);
        Some(message)
    } else {
        None
    }
}

impl SniperRng {
    pub fn downgrade_choice(
        &mut self,
        damage: i64,
        bullet_modulus: i32,
        factor: u32,
    ) -> Option<u32> {
        if damage <= 0 || factor == 0 {
            return None;
        }
        let modulus = (i64::from(bullet_modulus.max(1)) * i64::from(factor) / damage + 1) as u64;
        if u64::from(self.next()) % modulus == 0 {
            Some(self.next() % 16)
        } else {
            None
        }
    }

    /// Original draw order: timer, horizontal offset, vertical offset.
    pub fn ghost_refresh(&mut self) -> (u32, i16, i16) {
        (
            self.next() % 150,
            (self.next() % 128) as i16 - 64,
            (self.next() % 128) as i16 - 64,
        )
    }
}

/// Integer radial damage using a caller-selected radius and peak.
pub fn bomb_damage(peak: i64, radius: i64, dx: i64, dy: i64) -> i64 {
    if radius <= 0 || peak <= 0 {
        return 0;
    }
    let dx = i128::from(dx);
    let dy = i128::from(dy);
    let distance = crate::isqrt((dx * dx + dy * dy) as u128) as i64 / crate::UNITS_PER_PIXEL;
    peak * (radius - distance).max(0) / radius
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn historical_rng() {
        let mut r = SniperRng(1);
        assert_eq!([r.next(), r.next(), r.next()], [41, 18467, 6334]);
        assert_eq!(SniperRng(1).bullet_damage(0, 220000), 41000);
        assert_eq!(SniperRng(1).bullet_damage(2, 220000), 123000);
    }
    #[test]
    fn ghost_draw_order() {
        let mut rng = SniperRng(1);
        assert_eq!(rng.ghost_refresh(), (41, -29, -2));
    }
    #[test]
    fn losses_use_shared_floors_and_only_charge_bounty_on_change() {
        let cfg = crate::cfg::Cfg::parse(include_str!("../../../assets/ships/sniper.conf"));
        let settings =
            crate::settings::ShipSettings::from_cfg(&cfg, crate::settings::ShipKind::Warbird)
                .unwrap();
        let mut ship = crate::ship::Ship::spawn(&settings, 100, 100);
        ship.bounty = 2;
        assert_eq!(
            downgrade(&mut ship, 2, &settings),
            Some("Rotation speed decreased.")
        );
        assert_eq!(ship.rotation_rate, 160);
        assert_eq!(ship.bounty, 1);
        assert_eq!(downgrade(&mut ship, 2, &settings), None);
        assert_eq!(ship.bounty, 1);
        ship.capability |= crate::ship::flags::GHOST;
        ship.status |= crate::ship::flags::GHOST;
        assert_eq!(downgrade(&mut ship, 14, &settings), Some("Ghosting lost."));
        assert_eq!(ship.capability & crate::ship::flags::GHOST, 0);
        assert_eq!(ship.status & crate::ship::flags::GHOST, 0);
        assert_eq!(ship.bounty, 0);
    }
    #[test]
    fn radial_damage() {
        assert_eq!(bomb_damage(1000000, 80, 0, 0), 1000000);
        assert_eq!(bomb_damage(1000000, 80, 40000, 0), 500000);
        assert_eq!(bomb_damage(1000000, 80, 80000, 0), 0);
        assert_eq!(bomb_damage(1000000, 80, 60000, 80000), 0);
    }
}
