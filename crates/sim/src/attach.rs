//! Attaching to a teammate as a turret (F7), as Continuum does.
//!
//! Rules as both of plushmonkey's clients record them (zero and C
//! nullspace, `PlayerManager::AttachSelf`, `ShipController`):
//! - F7 while attached: detach. F7 while carrying turrets: drop them all.
//! - Otherwise, to attach: full energy; bounty at least the own ship's
//!   `AttachBounty`; not yourself; same team; target in a ship whose
//!   `TurretLimit` is above 0 and not yet full; not antiwarped.
//! - Attaching leaves a third of the energy (`energy * 0.333`) and starts the
//!   antiwarp settle time, as after a warp.
//! - A turret sits on its carrier (same position and velocity), can turn and
//!   fire, but its own thrust does nothing.
//! - A carrier with any turrets loses `TurretThrustPenalty` thrust and
//!   `TurretSpeedPenalty` top speed (once, not per turret).
//! - Death, leaving or changing ship detaches a turret and drops a carrier's
//!   turrets.

//!
//! "Lag attaching" (owner, 2026-12-16): a teammate who died less than
//! 0.7 s ago can still be attached to (the ASSS server, `PAttach`, never
//! checks for death, and zero allows it for 0.7 s of the explosion,
//! `kLagAttachTime`): the attacher lands where the ship blew up and, having
//! nothing to ride, is free at once.
use crate::player::EXPLOSION_TICKS;
use crate::world::{Event, World};

/// How long after a death the dead ship can still be attached to (zero's
/// `kLagAttachTime`, 0.7 s).
pub const LAG_ATTACH_TICKS: u32 = 70;

/// Why F7 did not attach (Continuum's reasons, shown as its messages).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttachRefusal {
    /// Not at full energy.
    LowEnergy,
    /// Bounty below the own ship's `AttachBounty`.
    LowBounty,
    /// The selected player is yourself.
    Yourself,
    /// The selected player is on another team.
    NotTeammate,
    /// The selected player is spectating.
    Spectator,
    /// The selected player is not in a ship (dead or gone), or that ship
    /// takes no turrets (`TurretLimit` 0).
    Unattachable,
    /// The target already carries `TurretLimit` turrets.
    Full,
    /// An enemy's antiwarp (or the settle time) is on us.
    Antiwarped,
}

impl AttachRefusal {
    /// What the player is told: Continuum's own messages (its client's
    /// strings, `reference/Continuum40-analysis`). Antiwarp: whose it is says
    /// [`Event::AntiwarpEngaged`]; of the settle time nobody is told.
    pub fn message(self) -> &'static str {
        match self {
            AttachRefusal::LowEnergy => "Not enough energy to attach.",
            AttachRefusal::LowBounty => "Bounty not high enough to attach.",
            AttachRefusal::Yourself => "Cannot attach to self.",
            AttachRefusal::NotTeammate => "Must attach to somebody of same frequency.",
            AttachRefusal::Spectator => "Cannot attach to a spectator.",
            AttachRefusal::Unattachable => "Target ship is not attachable.",
            AttachRefusal::Full => "Too many turrets already attached.",
            AttachRefusal::Antiwarped => "",
        }
    }
}

/// A dead player still inside the lag-attach window.
pub fn lag_attachable(t: &crate::player::Player) -> bool {
    t.is_dead() && EXPLOSION_TICKS.saturating_sub(t.explosion_ticks) < LAG_ATTACH_TICKS
}

impl World {
    /// The players riding on `carrier`, in id order.
    pub fn turrets_of(&self, carrier: u16) -> Vec<u16> {
        self.players
            .iter()
            .filter(|p| !p.left && p.attached_to == Some(carrier))
            .map(|p| p.id)
            .collect()
    }

    /// Detach everyone riding on `carrier`.
    pub(crate) fn drop_turrets(&mut self, carrier: u16) {
        for t in self.turrets_of(carrier) {
            self.detach(t);
        }
    }

    /// Detach player `id` from its carrier, if attached.
    pub(crate) fn detach(&mut self, id: u16) {
        let member = self.role == crate::remote::Role::Member;
        let p = &mut self.players[id as usize];
        if p.attached_to.take().is_some() {
            if member && p.remote.is_some() {
                self.sent
                    .push(crate::remote::Sent::DropRider { player: id });
            }
            self.events.push(Event::Detached { player: id });
        }
    }

    /// Detach `id` from its carrier and drop its own turrets (death,
    /// leaving, changing ship).
    pub(crate) fn unlink(&mut self, id: u16) {
        self.detach(id);
        self.drop_turrets(id);
    }

    /// F7 pressed by player `i` with `target` selected.
    pub(crate) fn attach_key(&mut self, i: usize, target: u16) {
        let id = i as u16;
        if self.players[i].attached_to.is_some() {
            self.detach(id);
            return;
        }
        if !self.turrets_of(id).is_empty() {
            self.drop_turrets(id);
            return;
        }
        match self.attach_check(i, target) {
            Ok(()) if self.players[target as usize].is_dead() => {
                // Lag attach: to where the ship blew up, and free.
                let (x, y) = {
                    let s = &self.players[target as usize].ship;
                    (s.x, s.y)
                };
                let settle = self.arena.weapons.antiwarp_settle_delay as u32;
                let p = &mut self.players[i];
                p.ship.x = x;
                p.ship.y = y;
                p.ship.vx = 0;
                p.ship.vy = 0;
                p.ship.energy = p.ship.energy * 333 / 1000;
                p.ship.fake_antiwarp_ticks = settle;
                self.events.push(Event::Attached {
                    player: id,
                    carrier: target,
                });
            }
            Ok(()) => {
                let settle = self.arena.weapons.antiwarp_settle_delay as u32;
                let p = &mut self.players[i];
                p.attached_to = Some(target);
                p.ship.energy = p.ship.energy * 333 / 1000;
                p.ship.fake_antiwarp_ticks = settle;
                self.events.push(Event::Attached {
                    player: id,
                    carrier: target,
                });
            }
            Err(reason) => {
                if reason == AttachRefusal::Antiwarped {
                    self.stopped_by_antiwarp(i);
                }
                self.events
                    .push(Event::AttachRefused { player: id, reason });
            }
        }
    }

    fn attach_check(&self, i: usize, target: u16) -> Result<(), AttachRefusal> {
        let me = &self.players[i];
        if me.ship.energy < me.ship.max_energy {
            return Err(AttachRefusal::LowEnergy);
        }
        if me.ship.bounty < self.ships[me.kind.index()].weapons.attach_bounty {
            return Err(AttachRefusal::LowBounty);
        }
        if target as usize == i {
            return Err(AttachRefusal::Yourself);
        }
        let Some(t) = self.players.get(target as usize) else {
            return Err(AttachRefusal::Unattachable);
        };
        if t.spectating {
            return Err(AttachRefusal::Spectator);
        }
        if t.frequency != me.frequency {
            return Err(AttachRefusal::NotTeammate);
        }
        // (One too far away to be heard of plays all the same.)
        if t.left || !(t.in_game || t.unheard) || t.attached_to.is_some() {
            return Err(AttachRefusal::Unattachable);
        }
        if t.is_dead() && !lag_attachable(t) {
            return Err(AttachRefusal::Unattachable);
        }
        let limit = self.ships[t.kind.index()].weapons.turret_limit as usize;
        if limit == 0 {
            return Err(AttachRefusal::Unattachable);
        }
        if self.turrets_of(target).len() >= limit {
            return Err(AttachRefusal::Full);
        }
        if self.antiwarped(i) {
            return Err(AttachRefusal::Antiwarped);
        }
        Ok(())
    }

    /// Turrets take their carrier's position and velocity (after movement).
    pub(crate) fn place_turrets(&mut self) {
        for i in 0..self.players.len() {
            let Some(c) = self.players[i].attached_to else {
                continue;
            };
            let (x, y, vx, vy) = {
                let s = &self.players[c as usize].ship;
                (s.x, s.y, s.vx, s.vy)
            };
            let s = &mut self.players[i].ship;
            s.x = x;
            s.y = y;
            s.vx = vx;
            s.vy = vy;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cfg::Cfg;
    use crate::map::TileMap;
    use crate::settings::{ArenaSettings, ShipKind, ShipSettings};
    use crate::ship::Input;

    const TRENCH: &str = include_str!("../../../assets/ships/trench.conf");

    fn world(cfg: &str) -> World {
        let cfg = Cfg::parse(cfg);
        let mut w = World::new(TileMap::empty());
        w.arena = ArenaSettings::from_cfg(&cfg);
        w.ships =
            ShipKind::ALL.map(|k| ShipSettings::from_cfg(&cfg, k).unwrap_or(ShipSettings::svs(k)));
        w
    }

    /// A Trench Wars arena with player 0 a Terrier and 1 a Spider (team 0)
    /// and 2 a Spider on team 1, all in play, the Spiders with bounty 5.
    fn trench() -> World {
        let mut w = world(TRENCH);
        w.add_player(ShipKind::Terrier, 0);
        w.add_player(ShipKind::Spider, 0);
        w.add_player(ShipKind::Spider, 1);
        w.step(&[]); // appear
        for p in &mut w.players {
            p.ship.bounty = 5;
            p.ship.energy = p.ship.max_energy;
        }
        w
    }

    fn f7(target: u16) -> Input {
        Input {
            attach: Some(target),
            ..Input::NONE
        }
    }

    fn refused(w: &World) -> Option<AttachRefusal> {
        w.events.iter().find_map(|e| match e {
            Event::AttachRefused { reason, .. } => Some(*reason),
            _ => None,
        })
    }

    #[test]
    fn attach_rides_with_carrier() {
        let mut w = trench();
        let full = w.players[1].ship.max_energy;
        w.step(&[Input::NONE, f7(0)]);
        assert_eq!(w.players[1].attached_to, Some(0));
        assert!(w.events.contains(&Event::Attached {
            player: 1,
            carrier: 0
        }));
        // A third left, plus this tick's recharge.
        let e = w.players[1].ship.energy;
        let third = full * 333 / 1000;
        assert!(e >= third && e < third + full / 100, "a third left: {e}");
        let go = Input {
            forward: true,
            ..Input::NONE
        };
        let turret = Input {
            forward: true,
            right: true,
            bullet: true,
            ..Input::NONE
        };
        let r0 = w.players[1].ship.rotation;
        let mut fired = false;
        for _ in 0..100 {
            w.step(&[go, turret]);
            let (c, t) = (&w.players[0].ship, &w.players[1].ship);
            assert_eq!((t.x, t.y, t.vx, t.vy), (c.x, c.y, c.vx, c.vy));
            fired |= w
                .events
                .iter()
                .any(|e| matches!(e, Event::Fired { player: 1, .. }));
        }
        assert_ne!(w.players[1].ship.rotation, r0, "a turret can turn");
        assert!(fired, "a turret can fire");
    }

    #[test]
    fn lag_attach_to_teammate_just_killed() {
        // Continuum: the server takes an attach to a player who has just
        // died (ASSS `PAttach` doesn't check); the attacher lands where the
        // ship blew up. zero allows it for 0.7 s of the explosion.
        let mut w = trench();
        let arena = w.arena;
        let at = (w.players[0].ship.x, w.players[0].ship.y);
        w.players[0].kill(&arena);
        for _ in 0..(LAG_ATTACH_TICKS - 5) {
            w.step(&[]);
        }
        w.players[1].ship.energy = w.players[1].ship.max_energy;
        w.players[1].ship.bounty = 5;
        w.step(&[Input::NONE, f7(0)]);
        assert_eq!(refused(&w), None);
        assert!(w.events.contains(&Event::Attached {
            player: 1,
            carrier: 0
        }));
        assert_eq!((w.players[1].ship.x, w.players[1].ship.y), at);
        assert_eq!(
            w.players[1].attached_to, None,
            "nothing to ride: free at once"
        );
    }

    #[test]
    fn no_lag_attach_after_the_window() {
        let mut w = trench();
        let arena = w.arena;
        w.players[0].kill(&arena);
        for _ in 0..(LAG_ATTACH_TICKS + 1) {
            w.step(&[]);
        }
        w.players[1].ship.energy = w.players[1].ship.max_energy;
        w.players[1].ship.bounty = 5;
        w.step(&[Input::NONE, f7(0)]);
        assert_eq!(refused(&w), Some(AttachRefusal::Unattachable));
    }

    #[test]
    fn attach_refusals() {
        let cases: [(u16, AttachRefusal); 3] = [
            (1, AttachRefusal::Yourself),
            (2, AttachRefusal::NotTeammate),
            (0, AttachRefusal::Unattachable), // set below: target a Spider
        ];
        for (n, (target, why)) in cases.into_iter().enumerate() {
            let mut w = trench();
            let target = if n == 2 {
                // Player 3: a teammate Spider (TurretLimit 0 in Trench Wars).
                let id = w.add_player(ShipKind::Spider, 0);
                w.step(&[]);
                id
            } else {
                target
            };
            w.players[1].ship.energy = w.players[1].ship.max_energy;
            w.step(&[Input::NONE, f7(target)]);
            assert_eq!(refused(&w), Some(why), "case {n}");
            assert_eq!(w.players[1].attached_to, None);
        }
        // Bounty under AttachBounty (3 for a Spider).
        let mut w = trench();
        w.players[1].ship.bounty = 2;
        w.step(&[Input::NONE, f7(0)]);
        assert_eq!(refused(&w), Some(AttachRefusal::LowBounty));
        // Not at full energy.
        let mut w = trench();
        w.players[1].ship.energy -= 1;
        w.step(&[Input::NONE, f7(0)]);
        assert_eq!(refused(&w), Some(AttachRefusal::LowEnergy));
        // A Terrier carrying 7 turrets is full.
        let mut w = trench();
        for _ in 0..7 {
            let id = w.add_player(ShipKind::Spider, 0);
            w.players[id as usize].attached_to = Some(0);
        }
        w.step(&[]);
        w.players[1].ship.energy = w.players[1].ship.max_energy;
        w.players[1].ship.bounty = 5;
        w.step(&[Input::NONE, f7(0)]);
        assert_eq!(refused(&w), Some(AttachRefusal::Full));
        assert_eq!(
            AttachRefusal::Full.message(),
            "Too many turrets already attached."
        );
        // A spectating teammate.
        let mut w = trench();
        let id = w.add_player(ShipKind::Terrier, 0);
        w.step(&[]);
        w.spectate(id, true);
        w.players[id as usize].frequency = 0;
        w.players[1].ship.energy = w.players[1].ship.max_energy;
        w.players[1].ship.bounty = 5;
        w.step(&[Input::NONE, f7(id)]);
        assert_eq!(refused(&w), Some(AttachRefusal::Spectator));
    }

    #[test]
    fn attachable_ships_follow_turret_limit() {
        // SVS: every ship takes 5 turrets; Trench Wars: only the Terrier.
        let svs = world(crate::settings::SVS_CFG);
        let tw = world(TRENCH);
        for k in ShipKind::ALL.iter().take(8) {
            assert_eq!(svs.ships[k.index()].weapons.turret_limit, 5, "{k:?}");
            let want = if *k == ShipKind::Terrier { 7 } else { 0 };
            assert_eq!(tw.ships[k.index()].weapons.turret_limit, want, "{k:?}");
        }
    }

    #[test]
    fn f7_again_detaches() {
        let mut w = trench();
        w.step(&[Input::NONE, f7(0)]);
        w.step(&[Input::NONE, f7(0)]);
        assert_eq!(w.players[1].attached_to, None);
        assert!(w.events.contains(&Event::Detached { player: 1 }));
    }

    #[test]
    fn detach_turrets_drops_all() {
        let mut w = trench();
        w.step(&[Input::NONE, f7(0)]);
        let drop = Input {
            detach_turrets: true,
            ..Input::NONE
        };
        w.step(&[drop]);
        assert_eq!(w.players[1].attached_to, None);
        // The carrier's own F7 drops them too.
        let mut w = trench();
        w.step(&[Input::NONE, f7(0)]);
        w.step(&[f7(1)]);
        assert_eq!(w.players[1].attached_to, None);
        assert_eq!(w.players[0].attached_to, None, "the carrier did not attach");
    }

    #[test]
    fn carrier_death_detaches_all() {
        let mut w = trench();
        w.step(&[Input::NONE, f7(0)]);
        w.kill(0, 2);
        assert_eq!(w.players[1].attached_to, None);
        // And a turret's death detaches it.
        let mut w = trench();
        w.step(&[Input::NONE, f7(0)]);
        w.kill(1, 2);
        assert!(w.turrets_of(0).is_empty());
    }

    #[test]
    fn turret_penalties_slow_carrier() {
        // Terrier: TurretThrustPenalty 1, TurretSpeedPenalty 150, applied
        // once however many turrets.
        let top = |turrets: usize| {
            let mut w = trench();
            for n in 0..turrets {
                let id = w.add_player(ShipKind::Spider, 0);
                w.players[id as usize].attached_to = Some(0);
                let _ = n;
            }
            let go = Input {
                forward: true,
                ..Input::NONE
            };
            for _ in 0..3000 {
                let mut inputs = vec![Input::NONE; w.players.len()];
                inputs[0] = go;
                w.step(&inputs);
                w.players[0].ship.y = 512 * crate::UNITS_PER_TILE; // stay off walls
                w.players[0].ship.x = 512 * crate::UNITS_PER_TILE;
            }
            let s = &w.players[0].ship;
            crate::isqrt((s.vx * s.vx + s.vy * s.vy) as u128) as i64
        };
        let (free, one, two) = (top(0), top(1), top(2));
        assert!(free > one, "turrets slow the carrier: {free} vs {one}");
        assert_eq!(one, two, "the penalty is not per turret");
    }
}
