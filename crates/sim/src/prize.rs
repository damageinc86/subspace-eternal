//! Prizes ("greens"): choosing a random prize and applying its effect.
//!
//! Rules and messages from plushmonkey's nullspace (C++, MIT licence,
//! `ShipController.cpp` `ApplyPrize`/`GeneratePrize`; see
//! `THIRD_PARTY_NOTICES.md`), written for Subspace Eternal on 2026-11-28 and
//! cross-checked against nullspace-rs `prize.rs` (no licence: read for the
//! rules only). Ours: integer-only, deterministic seeds, the caller shows
//! the messages.
//!
//! Used now for the random prizes a ship gets when it starts
//! (`InitialBounty`); green pickups on the map come with Milestone 4
//! phase 5.

use crate::rng::VieRng;
use crate::settings::{ArenaSettings, ShipSettings};
use crate::ship::{flags, Ship, ENERGY_UNITS};

/// Prize ids (a negative id is the "bad" version of the same prize).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Prize {
    None = 0,
    Recharge,
    Energy,
    Rotation,
    Stealth,
    Cloak,
    XRadar,
    Warp,
    Guns,
    Bombs,
    BouncingBullets,
    Thruster,
    TopSpeed,
    FullCharge,
    EngineShutdown,
    Multifire,
    Proximity,
    Super,
    Shields,
    Shrapnel,
    Antiwarp,
    Repel,
    Burst,
    Decoy,
    Thor,
    Multiprize,
    Brick,
    Rocket,
    Portal,
}

pub const PRIZE_COUNT: i32 = 29;

impl Prize {
    const ALL: [Prize; 29] = [
        Prize::None,
        Prize::Recharge,
        Prize::Energy,
        Prize::Rotation,
        Prize::Stealth,
        Prize::Cloak,
        Prize::XRadar,
        Prize::Warp,
        Prize::Guns,
        Prize::Bombs,
        Prize::BouncingBullets,
        Prize::Thruster,
        Prize::TopSpeed,
        Prize::FullCharge,
        Prize::EngineShutdown,
        Prize::Multifire,
        Prize::Proximity,
        Prize::Super,
        Prize::Shields,
        Prize::Shrapnel,
        Prize::Antiwarp,
        Prize::Repel,
        Prize::Burst,
        Prize::Decoy,
        Prize::Thor,
        Prize::Multiprize,
        Prize::Brick,
        Prize::Rocket,
        Prize::Portal,
    ];

    /// The prize for an id (the sign is ignored).
    pub fn from_id(id: i32) -> Option<Prize> {
        Prize::ALL.get(id.unsigned_abs() as usize).copied()
    }

    /// Message shown when the prize is received (or lost, for negative).
    pub fn message(self, negative: bool) -> &'static str {
        let i = self as usize;
        if negative {
            NEGATIVE_MESSAGES[i]
        } else {
            POSITIVE_MESSAGES[i]
        }
    }
}

const POSITIVE_MESSAGES: [&str; 29] = [
    "",
    "Charge rate increased.",
    "Maximum energy level increased.",
    "Rotation speed increased.",
    "Stealth available.",
    "Cloak available.",
    "X-Radar available.",
    "Warp!",
    "Guns upgraded.",
    "Bombs upgraded.",
    "Bouncing bullets.",
    "Thrusters upgraded.",
    "Top speed increased.",
    "Full charge.",
    "Engines shut-down.",
    "MultiFire bullets.",
    "Proximity bombs.",
    "Temporary SuperPower!",
    "Temporary Shields.",
    "Shrapnel increased.",
    "AntiWarp available.",
    "Repeller increased.",
    "Burst increased.",
    "Decoy increased.",
    "Thor's hammer increased.",
    "MultiPrize!",
    "Brick increased.",
    "Rocket Increased.",
    "Portal increased.",
];

const NEGATIVE_MESSAGES: [&str; 29] = [
    "",
    "Charge rate decreased.",
    "Maximum energy level decreased.",
    "Rotation speed decreased.",
    "Stealth lost.",
    "Cloak lost.",
    "X-Radar lost.",
    "Warp!",
    "Guns downgraded.",
    "Bombs downgraded.",
    "Bouncing bullets lost.",
    "Thrusters downgraded.",
    "Top speed reduced.",
    "Energy depleted.",
    "Engines shut-down (severe).",
    "MultiFire lost.",
    "Proximity bombs lost.",
    "",
    "",
    "Shrapnel reduced.",
    "AntiWarp lost.",
    "Repeller lost.",
    "Burst lost.",
    "Decoy lost.",
    "Thor's hammer lost.",
    "",
    "Brick lost.",
    "Rocket lost.",
    "Portal lost.",
];

/// A random prize id from the `[PrizeWeight]` table (0 if all weights are
/// 0). With `negative_allowed`, one in `PrizeNegativeFactor` is negative.
pub fn generate_prize_id(arena: &ArenaSettings, rng: &mut VieRng, negative_allowed: bool) -> i32 {
    let weights = &arena.weapons.prize_weights;
    let total: u32 = weights.iter().map(|&w| w as u32).sum();
    if total == 0 {
        return 0;
    }
    let mut random = rng.next();
    let mut weight = 0;
    for (i, &w) in weights.iter().enumerate() {
        weight += w as u32;
        if random % total < weight {
            random = rng.next();
            let factor = arena.weapons.prize_negative_factor;
            if !negative_allowed || factor == 0 || !random.is_multiple_of(factor as u32) {
                return i as i32 + 1;
            }
            return -(i as i32 + 1);
        }
    }
    0
}

/// The prize of the green a killed ship leaves (0: none): from
/// `[DPrizeWeight]` where the arena uses it, else as any other green's.
pub fn death_prize_id(arena: &ArenaSettings, rng: &mut VieRng) -> i32 {
    let Some((nothing, weights)) = &arena.weapons.death_prize_weights else {
        return generate_prize_id(arena, rng, false);
    };
    let total = weights
        .iter()
        .fold(u32::from(*nothing), |t, &w| t + u32::from(w));
    if total == 0 {
        return 0;
    }
    let mut r = rng.next() % total;
    if r < u32::from(*nothing) {
        return 0;
    }
    r -= u32::from(*nothing);
    for (i, &w) in weights.iter().enumerate() {
        if r < u32::from(w) {
            return i as i32 + 1;
        }
        r -= u32::from(w);
    }
    0
}

/// Prizes that multiprize and start-up prizes never give.
fn is_valid_multiprize_id(id: i32) -> bool {
    !matches!(id, 0 | 14 | 18 | 17 | 25 | 7)
}

/// What a prize did, for messages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PrizeResult {
    pub prize: Prize,
    pub negative: bool,
    /// The value was already at its maximum (or minimum, if negative).
    pub at_limit: bool,
}

/// The random prizes a ship gets when it starts: `count` (its
/// `InitialBounty`) prizes, skipping ones not allowed (warp, engine
/// shutdown, super, shields, multiprize, brick). Seeded by the tick.
pub fn apply_random_prizes(
    s: &ShipSettings,
    arena: &ArenaSettings,
    ship: &mut Ship,
    tick: u32,
    count: i32,
) {
    let mut rng = VieRng::new(tick as i32);
    let mut applied = 0;
    for _ in 0..9999 {
        if applied >= count {
            break;
        }
        let id = generate_prize_id(arena, &mut rng, false);
        if is_valid_multiprize_id(id)
            && id != Prize::Brick as i32
            && apply_prize(s, arena, ship, tick, id).is_some()
        {
            applied += 1;
        }
    }
}

/// Apply prize `id` (negative = the bad version) to a ship. The Warp prize
/// moves the ship, which the caller does. Returns `None` for an unknown id.
pub fn apply_prize(
    s: &ShipSettings,
    arena: &ArenaSettings,
    ship: &mut Ship,
    tick: u32,
    id: i32,
) -> Option<PrizeResult> {
    let mut prize = Prize::from_id(id)?;
    let negative = id < 0;
    let w = &s.weapons;
    let mut at_limit = false;

    // Raise or lower a value between its initial and maximum value.
    fn step<T: Copy + PartialOrd>(
        value: &mut T,
        negative: bool,
        up: impl Fn(T) -> T,
        down: impl Fn(T) -> T,
        low: T,
        high: T,
    ) -> bool {
        if negative {
            *value = down(*value);
            if *value < low {
                *value = low;
                return true;
            }
        } else {
            *value = up(*value);
            if *value > high {
                *value = high;
                return true;
            }
        }
        false
    }
    // Gain or lose a capability.
    let toggle = |ship: &mut Ship, flag: u8| -> bool {
        let had = ship.capability & flag != 0;
        if negative {
            ship.capability &= !flag;
            had
        } else {
            ship.capability |= flag;
            !had
        }
    };
    // Gain or lose one of an item.
    let item = |count: &mut u8, max: u8| -> bool {
        if negative {
            let at = *count == 1;
            *count = count.saturating_sub(1);
            at
        } else {
            *count = count.saturating_add(1);
            if *count > max {
                *count = max;
                return true;
            }
            false
        }
    };

    match prize {
        Prize::None => {
            let mut rng = VieRng::new(tick as i32);
            for _ in 0..9999 {
                let r = generate_prize_id(arena, &mut rng, false);
                if is_valid_multiprize_id(r) {
                    apply_prize(s, arena, ship, tick, r);
                    break;
                }
            }
        }
        Prize::Recharge => {
            let u = s.upgrade_recharge as u32;
            at_limit = step(
                &mut ship.recharge,
                negative,
                |v| v + u,
                |v| v.saturating_sub(u),
                s.initial_recharge as u32,
                s.maximum_recharge as u32,
            );
        }
        Prize::Energy => {
            let u = s.upgrade_energy as u32 * ENERGY_UNITS;
            at_limit = step(
                &mut ship.max_energy,
                negative,
                |v| v + u,
                |v| v.saturating_sub(u),
                s.initial_energy as u32 * ENERGY_UNITS,
                s.maximum_energy as u32 * ENERGY_UNITS,
            );
        }
        Prize::Rotation => {
            let u = s.upgrade_rotation;
            at_limit = step(
                &mut ship.rotation_rate,
                negative,
                |v| v.wrapping_add(u),
                |v| v.saturating_sub(u),
                s.initial_rotation,
                s.maximum_rotation,
            );
        }
        Prize::Thruster => {
            let u = s.upgrade_thrust;
            at_limit = step(
                &mut ship.thrust,
                negative,
                |v| v.wrapping_add(u),
                |v| v.saturating_sub(u),
                s.initial_thrust,
                s.maximum_thrust,
            );
        }
        Prize::TopSpeed => {
            let u = s.upgrade_speed;
            at_limit = step(
                &mut ship.speed,
                negative,
                |v| v.wrapping_add(u),
                |v| v.saturating_sub(u),
                s.initial_speed,
                s.maximum_speed,
            );
        }
        Prize::Stealth | Prize::Cloak | Prize::XRadar | Prize::Antiwarp => {
            let (status, flag) = match prize {
                Prize::Stealth => (w.stealth_status, flags::STEALTH),
                Prize::Cloak => (w.cloak_status, flags::CLOAK),
                Prize::XRadar => (w.xradar_status, flags::XRADAR),
                _ => (w.antiwarp_status, flags::ANTIWARP),
            };
            if status == 0 {
                prize = Prize::FullCharge;
            } else {
                at_limit = toggle(ship, flag);
            }
        }
        Prize::Warp => {
            if negative {
                prize = Prize::FullCharge;
            }
        }
        Prize::Guns => {
            at_limit = step(
                &mut ship.guns,
                negative,
                |v| v.saturating_add(1),
                |v| v.saturating_sub(1),
                w.initial_guns,
                w.max_guns,
            );
        }
        Prize::Bombs => {
            at_limit = step(
                &mut ship.bombs,
                negative,
                |v| v.saturating_add(1),
                |v| v.saturating_sub(1),
                w.initial_bombs,
                w.max_bombs,
            );
        }
        Prize::BouncingBullets => at_limit = toggle(ship, flags::BOUNCING_BULLETS),
        Prize::Multifire => {
            at_limit = toggle(ship, flags::MULTIFIRE);
        }
        Prize::Proximity => at_limit = toggle(ship, flags::PROXIMITY),
        Prize::EngineShutdown => {
            let mut t = arena.engine_shutdown_time as i32;
            if negative {
                t *= 3;
            }
            ship.shut_down_engines(t);
        }
        Prize::Super => {
            let mut rng = VieRng::new(tick as i32);
            if w.super_time > 0 {
                let t = rng.next() % w.super_time;
                if t > ship.super_ticks {
                    ship.super_ticks = t;
                }
            }
        }
        Prize::Shields => ship.shield_ticks = w.shield_time,
        Prize::Shrapnel => {
            if negative {
                at_limit = ship.shrapnel <= w.shrapnel_rate;
                ship.shrapnel = ship.shrapnel.saturating_sub(w.shrapnel_rate);
            } else {
                ship.shrapnel = ship.shrapnel.saturating_add(w.shrapnel_rate);
                if ship.shrapnel > w.shrapnel_max {
                    ship.shrapnel = w.shrapnel_max;
                    at_limit = true;
                }
            }
        }
        Prize::Repel => at_limit = item(&mut ship.repels, w.max_repel),
        Prize::Burst => at_limit = item(&mut ship.bursts, w.max_burst),
        Prize::Decoy => at_limit = item(&mut ship.decoys, w.max_decoy),
        Prize::Thor => at_limit = item(&mut ship.thors, w.max_thor),
        Prize::Brick => at_limit = item(&mut ship.bricks, w.max_brick),
        Prize::Rocket => at_limit = item(&mut ship.rockets, w.max_rocket),
        Prize::Portal => at_limit = item(&mut ship.portals, w.max_portal),
        Prize::Multiprize => {
            let mut rng = VieRng::new(tick as i32);
            for _ in 0..arena.weapons.multi_prize_count.max(0) {
                for _ in 0..9999 {
                    let r = generate_prize_id(arena, &mut rng, false);
                    if is_valid_multiprize_id(r) {
                        apply_prize(s, arena, ship, tick, r);
                        break;
                    }
                }
            }
        }
        Prize::FullCharge => {}
    }

    if prize == Prize::FullCharge {
        ship.energy = if negative { 1 } else { ship.max_energy };
    }

    Some(PrizeResult {
        prize,
        negative,
        at_limit,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::ShipKind;

    #[test]
    fn greens_of_killed_ships_have_their_own_weights() {
        use crate::cfg::Cfg;
        let mut text = String::from("[PrizeWeight]\nGun=50\nBomb=20\n");
        let off = ArenaSettings::from_cfg(&Cfg::parse(&text));
        text += "[Prize]\nUseDeathPrizeWeights=1\n";
        text += "[DPrizeWeight]\nNullPrize=10\nDecoy=20\nPortal=10\n";
        let on = ArenaSettings::from_cfg(&Cfg::parse(&text));
        // Off: the very same prizes as before, dice included.
        let (mut a, mut b) = (VieRng::new(77), VieRng::new(77));
        for _ in 0..200 {
            let id = generate_prize_id(&off, &mut b, false);
            assert_eq!(death_prize_id(&off, &mut a), id);
        }
        let mut seen = [0u32; 29];
        for _ in 0..4_000 {
            seen[death_prize_id(&on, &mut a) as usize] += 1;
        }
        let (none, decoy, portal) = (seen[0], seen[23], seen[28]);
        assert_eq!(none + decoy + portal, 4_000, "{seen:?}");
        assert!((800..1200).contains(&none) && (1800..2200).contains(&decoy));
        // Greens on the map keep `[PrizeWeight]`.
        assert!((0..50).all(|_| [8, 9].contains(&generate_prize_id(&on, &mut a, false))));
        // Switched on with nothing listed: no greens.
        let bare = Cfg::parse("[Prize]\nUseDeathPrizeWeights=1\n[PrizeWeight]\nGun=5\n");
        assert_eq!(death_prize_id(&ArenaSettings::from_cfg(&bare), &mut a), 0);
    }

    #[test]
    fn prize_ids_follow_the_weight_table() {
        let arena = ArenaSettings::svs();
        let mut rng = VieRng::new(1234);
        let mut seen = [0u32; 29];
        for _ in 0..20_000 {
            let id = generate_prize_id(&arena, &mut rng, true);
            assert!(id != 0 && id.abs() <= 28);
            seen[id.unsigned_abs() as usize] += 1;
        }
        // QuickCharge (80) much more common than AllWeapons/Super (10).
        assert!(seen[1] > 3 * seen[17], "{seen:?}");
    }

    #[test]
    fn svs_ships_start_with_their_bounty_of_prizes() {
        let arena = ArenaSettings::svs();
        for kind in ShipKind::CLASSIC {
            let s = ShipSettings::svs(kind);
            let mut ship = Ship::spawn(&s, 0, 0);
            let before = ship;
            apply_random_prizes(&s, &arena, &mut ship, 77, s.weapons.initial_bounty as i32);
            if s.weapons.initial_bounty > 0 {
                assert_ne!(ship, before, "{kind:?}");
            }
            // Never beyond the maximums.
            assert!(ship.guns <= s.weapons.max_guns && ship.bombs <= s.weapons.max_bombs);
            assert!(ship.max_energy <= s.maximum_energy as u32 * 1000);
            assert!(ship.speed <= s.maximum_speed && ship.thrust <= s.maximum_thrust);
            assert_eq!(ship.bricks, before.bricks); // never bricks
        }
    }

    #[test]
    fn single_prizes() {
        let arena = ArenaSettings::svs();
        let s = ShipSettings::svs(ShipKind::Warbird);
        let mut ship = Ship::spawn(&s, 0, 0);
        let g = ship.guns;
        apply_prize(&s, &arena, &mut ship, 1, Prize::Guns as i32);
        assert_eq!(ship.guns, (g + 1).min(s.weapons.max_guns));
        let r = apply_prize(&s, &arena, &mut ship, 1, -(Prize::Guns as i32)).unwrap();
        assert!(r.negative);
        apply_prize(&s, &arena, &mut ship, 1, Prize::Repel as i32);
        assert!(ship.repels >= 1);
        ship.energy = 5;
        apply_prize(&s, &arena, &mut ship, 1, Prize::FullCharge as i32);
        assert_eq!(ship.energy, ship.max_energy);
        apply_prize(&s, &arena, &mut ship, 1, -(Prize::FullCharge as i32));
        assert_eq!(ship.energy, 1);
        apply_prize(&s, &arena, &mut ship, 1, Prize::Multifire as i32);
        assert!(ship.capability & flags::MULTIFIRE != 0);
        apply_prize(&s, &arena, &mut ship, 1, Prize::EngineShutdown as i32);
        assert_eq!(ship.shutdown_ticks, 700);
    }
}
