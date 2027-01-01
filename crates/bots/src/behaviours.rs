//! The built-in behaviours, built from the parts in [`crate::nodes`].
//!
//! - Pub fighter: after zero's SVS Warbird (MIT).
//! - Duelist: after zero's Trench Wars solo tree (MIT).
//! - Turret: after the MERVBot and ASSS turrets (facts only).

use crate::king;
use crate::nodes::*;
use crate::tree::{leaf, not, ok, par, sel, seq, Node};
use sim::settings::ShipKind;

/// A built-in behaviour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Behaviour {
    PubFighter,
    Duelist,
    Turret,
    BaseSpider,
    BaseShark,
    BaseTerrier,
    BaseJavelin,
    /// zero's Trench Wars `solo`; keeps the lineup's ship and frequency
    /// (owner, 2026-12-03).
    ZeroSolo,
    /// zero's Trench Wars `turret` (its bomber riders fight: owner).
    ZeroTurret,
    /// Base Duel team anchor (Marvin's Devastation brain; owner,
    /// 2026-12-15).
    BaseDuelAnchor,
    /// Base Duel team rusher.
    BaseDuelRusher,
    WarzoneFlagging,
    /// Killer Wasp: whatever role he has (owner, 2026-12-30).
    KillerWasp,
    /// A Pub fighter for Team versus (owner, 2026-12-30).
    VersusFighter,
    /// A Pub fighter who knows about crowns (owner, 2026-12-30).
    KingFighter,
    /// A Duelist who does.
    KingDuelist,
}

impl Behaviour {
    pub const ALL: [Behaviour; 16] = [
        Behaviour::PubFighter,
        Behaviour::Duelist,
        Behaviour::Turret,
        Behaviour::BaseSpider,
        Behaviour::BaseShark,
        Behaviour::BaseTerrier,
        Behaviour::BaseJavelin,
        Behaviour::ZeroSolo,
        Behaviour::ZeroTurret,
        Behaviour::BaseDuelAnchor,
        Behaviour::BaseDuelRusher,
        Behaviour::WarzoneFlagging,
        Behaviour::KillerWasp,
        Behaviour::VersusFighter,
        Behaviour::KingFighter,
        Behaviour::KingDuelist,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Behaviour::PubFighter => "Pub fighter",
            Behaviour::Duelist => "Duelist",
            Behaviour::Turret => "Turret",
            Behaviour::BaseSpider => "Base Spider",
            Behaviour::BaseShark => "Base Shark",
            Behaviour::BaseTerrier => "Base Terrier",
            Behaviour::BaseJavelin => "Base Javelin",
            Behaviour::ZeroSolo => "Zero solo",
            Behaviour::ZeroTurret => "Zero turret",
            Behaviour::BaseDuelAnchor => "Base Duel anchor",
            Behaviour::BaseDuelRusher => "Base Duel rusher",
            Behaviour::WarzoneFlagging => "Warzone Flagging",
            Behaviour::KillerWasp => "Killer Wasp",
            Behaviour::VersusFighter => "Versus fighter",
            Behaviour::KingFighter => "King fighter",
            Behaviour::KingDuelist => "King duelist",
        }
    }

    /// Read a behaviour name, any letter case; "pub" and "duel" also work.
    pub fn parse(s: &str) -> Option<Behaviour> {
        let s = s.trim().to_lowercase();
        match s.as_str() {
            "pub" | "pub fighter" | "pubfighter" | "fighter" => Some(Behaviour::PubFighter),
            "duel" | "duelist" => Some(Behaviour::Duelist),
            "turret" => Some(Behaviour::Turret),
            "base spider" | "basespider" => Some(Behaviour::BaseSpider),
            "base shark" | "baseshark" => Some(Behaviour::BaseShark),
            "base terrier" | "baseterrier" => Some(Behaviour::BaseTerrier),
            "base javelin" | "basejavelin" | "base jav" => Some(Behaviour::BaseJavelin),
            "zero solo" | "zerosolo" => Some(Behaviour::ZeroSolo),
            "zero turret" | "zeroturret" => Some(Behaviour::ZeroTurret),
            "base duel anchor" | "bd anchor" | "bdanchor" => Some(Behaviour::BaseDuelAnchor),
            "base duel rusher" | "bd rusher" | "bdrusher" => Some(Behaviour::BaseDuelRusher),
            "warzone flagging" | "warzone" => Some(Behaviour::WarzoneFlagging),
            "killer wasp" | "killerwasp" | "wasp" => Some(Behaviour::KillerWasp),
            "versus fighter" | "versus" => Some(Behaviour::VersusFighter),
            "king fighter" | "kingfighter" | "king" => Some(Behaviour::KingFighter),
            "king duelist" | "kingduelist" => Some(Behaviour::KingDuelist),
            _ => None,
        }
    }

    /// One line for the editors.
    pub fn help(self) -> &'static str {
        match self {
            Behaviour::PubFighter => {
                "Pub fighter: roams, grabs greens, hunts the nearest enemy, dodges and retreats when low."
            }
            Behaviour::Duelist => {
                "Duelist: picks the nearest enemy and stays on it; rushes when stronger, backs off and dodges when weak."
            }
            Behaviour::Turret => "Turret: stays where it appears and fires at enemies within half a screen.",
            Behaviour::BaseSpider => {
                "Base Spider: zero's Trench Wars basing bot (its Spider tree in a Warbird, Spider, Weasel or Lancaster): rides a Terrier toward the base, fights its way to the flag room, claims flags."
            }
            Behaviour::BaseShark => {
                "Base Shark: zero's Trench Wars basing bot (its Shark tree): mines the flags and entrances, repels incoming bombs, rushes enemies in the flag room."
            }
            Behaviour::BaseTerrier => {
                "Base Terrier: zero's Trench Wars basing bot (its Terrier tree): carries turrets, waits below the entrance until it's safe, then holds the safest corner of the flag room."
            }
            Behaviour::BaseJavelin => {
                "Base Javelin: zero's Trench Wars basing bot (its Javelin tree in a Javelin or Leviathan): stays near its Terrier and bounces bombs into the flag room."
            }
            Behaviour::ZeroSolo => {
                "Zero solo: zero's Trench Wars solo bot (its Warbird fighting): hunts the nearest enemy; keeps the ship and freq set here."
            }
            Behaviour::ZeroTurret => {
                "Zero turret: zero's Trench Wars turret team: a Terrier carries the others, who ride it and shoot."
            }
            Behaviour::BaseDuelAnchor => {
                "Base Duel anchor: holds the base for its team at a safe distance, backs off from incoming fire; teammates attach to it."
            }
            Behaviour::WarzoneFlagging => {
                "Warzone Flagging: collects, deposits and defends flags with its team."
            }
            Behaviour::KillerWasp => {
                "Killer Wasp: queen, hauler, pusher or fighter, as its team needs it. Only in the Killer Wasp mode."
            }
            Behaviour::VersusFighter => {
                "Versus fighter: for Team versus: stays with its team, helps against the weakest enemy, falls back when hurt, spends its items to live."
            }
            Behaviour::KingFighter => {
                "King fighter: a Pub fighter for King of the Hill: hunts crowns, takes care on its last life, looks for kills when its time runs low."
            }
            Behaviour::KingDuelist => {
                "King duelist: a Duelist for King of the Hill: hunts crowns, takes care on its last life, looks for kills when its time runs low."
            }
            Behaviour::BaseDuelRusher => {
                "Base Duel rusher: pushes through the base toward the enemy tile and touches it to win the round."
            }
        }
    }

    /// Whether this is one of the Trench Wars base behaviours, which run
    /// zero's own basing bot (`crate::zero::basing`; zero picks the tree
    /// by ship).
    /// zero's basing tree for a ship (`BasingBehavior::CreateTree` picks
    /// it by the ship): Javelin and Leviathan fly the Javelin's, the
    /// Terrier and Shark their own, every other ship the Spider's (the
    /// Nightwasp too: Spider's settings).
    pub fn basing_for(ship: ShipKind) -> Behaviour {
        match ship {
            ShipKind::Javelin | ShipKind::Leviathan => Behaviour::BaseJavelin,
            ShipKind::Terrier => Behaviour::BaseTerrier,
            ShipKind::Shark => Behaviour::BaseShark,
            _ => Behaviour::BaseSpider,
        }
    }

    /// The name shown for this behaviour on `ship`: a zero basing bot in
    /// a ship with no basing style of its own (it borrows the Spider's or
    /// the Javelin's) shows plain "Basing" (owner, 2026-12-03); files keep
    /// [`Behaviour::name`].
    pub fn shown_name(self, ship: ShipKind) -> &'static str {
        match self.basing_ship() {
            Some(own) if own != ship => "Basing",
            _ => self.name(),
        }
    }

    /// A zero basing behaviour's own ship.
    pub fn basing_ship(self) -> Option<ShipKind> {
        match self {
            Behaviour::BaseSpider => Some(ShipKind::Spider),
            Behaviour::BaseShark => Some(ShipKind::Shark),
            Behaviour::BaseTerrier => Some(ShipKind::Terrier),
            Behaviour::BaseJavelin => Some(ShipKind::Javelin),
            _ => None,
        }
    }

    pub fn is_zero_basing(self) -> bool {
        matches!(
            self,
            Behaviour::BaseSpider
                | Behaviour::BaseShark
                | Behaviour::BaseTerrier
                | Behaviour::BaseJavelin
        )
    }

    /// zero's behaviour a zero bot starts in (`None`: not a zero bot).
    pub fn zero_start(self) -> Option<crate::brain::ZeroBehavior> {
        use crate::brain::ZeroBehavior;
        match self {
            b if b.is_zero_basing() => Some(ZeroBehavior::Basing),
            Behaviour::ZeroSolo => Some(ZeroBehavior::Solo),
            Behaviour::ZeroTurret => Some(ZeroBehavior::Turret),
            _ => None,
        }
    }

    /// A Base Duel bot's role (`crate::zero::baseduel::ROLE_*`).
    pub fn base_duel_role(self) -> Option<i32> {
        use crate::baseduel::{ROLE_ANCHOR, ROLE_RUSHER};
        match self {
            Behaviour::BaseDuelAnchor => Some(ROLE_ANCHOR),
            Behaviour::BaseDuelRusher => Some(ROLE_RUSHER),
            _ => None,
        }
    }

    /// The behaviour's tree (zero bots don't use it: their `ZeroBrain`
    /// runs zero's trees).
    pub fn tree(self) -> Node {
        match self {
            Behaviour::PubFighter | Behaviour::WarzoneFlagging | Behaviour::KillerWasp => {
                pub_fighter()
            }
            Behaviour::Duelist => duelist(),
            Behaviour::KingFighter => king_fighter(),
            Behaviour::KingDuelist => king_duelist(),
            Behaviour::Turret => turret(),
            Behaviour::BaseSpider => crate::basing::spider(),
            Behaviour::BaseShark => crate::basing::shark(),
            Behaviour::BaseTerrier => crate::basing::terrier(),
            Behaviour::BaseJavelin => crate::basing::javelin(),
            Behaviour::ZeroSolo => duelist(),
            Behaviour::ZeroTurret => turret(),
            Behaviour::BaseDuelAnchor | Behaviour::BaseDuelRusher => duelist(),
            Behaviour::VersusFighter => versus_fighter(),
        }
    }
}

fn pub_fighter() -> Node {
    sel(vec![
        // Defence first: repel, or warp to our portal when we can't.
        seq(vec![leaf(danger), leaf(use_repel)]),
        seq(vec![
            leaf(danger),
            not(leaf(has_repel)),
            leaf(portal_laid),
            leaf(warp_out),
        ]),
        seq(vec![
            leaf(pick_nearest_enemy),
            ok(leaf(multifire_by_range)),
            ok(leaf(antiwarp_by_energy)),
            ok(leaf(lay_portal)),
            sel(vec![
                seq(vec![not(leaf(target_in_line)), leaf(path_to_target)]),
                seq(vec![
                    leaf(compute_aim),
                    par(vec![
                        seq(vec![leaf(hover_leash), leaf(face_aim)]),
                        ok(seq(vec![
                            leaf(near_wall),
                            leaf(target_near_15),
                            leaf(use_burst),
                        ])),
                        ok(seq(vec![
                            leaf(energy_above_65),
                            leaf(target_near_10),
                            leaf(fire_bomb_if_hits),
                        ])),
                        ok(seq(vec![leaf(energy_above_30), leaf(fire_bullet_if_hits)])),
                    ]),
                ]),
            ]),
        ]),
        leaf(go_to_green),
        leaf(roam),
    ])
}

/// [`pub_fighter`] with [`crate::versus`]'s parts.
fn versus_fighter() -> Node {
    use crate::versus as v;
    sel(vec![
        leaf(v::wait),
        leaf(crate::versus_attach::ride),
        seq(vec![leaf(danger), leaf(v::repel_helps), leaf(use_repel)]),
        seq(vec![
            leaf(danger),
            not(leaf(has_repel)),
            leaf(portal_laid),
            leaf(warp_out),
        ]),
        leaf(crate::versus_attach::reinforce),
        seq(vec![
            leaf(v::pick_enemy),
            leaf(crate::versus_attach::ask),
            ok(leaf(multifire_by_range)),
            ok(leaf(antiwarp_by_energy)),
            ok(leaf(lay_portal)),
            ok(leaf(v::drop_decoy)),
            ok(leaf(v::rocket_away)),
            sel(vec![
                seq(vec![not(leaf(target_in_line)), leaf(v::chase)]),
                seq(vec![
                    leaf(compute_aim),
                    par(vec![
                        seq(vec![leaf(v::distance), leaf(v::face)]),
                        ok(seq(vec![
                            leaf(energy_above_65),
                            leaf(v::target_beyond_blast),
                            leaf(fire_bomb_if_hits),
                        ])),
                        ok(seq(vec![leaf(energy_above_30), leaf(fire_bullet_if_hits)])),
                    ]),
                ]),
            ]),
        ]),
        leaf(v::near_green),
        leaf(v::advance),
        leaf(roam),
    ])
}

fn duelist() -> Node {
    sel(vec![
        seq(vec![leaf(danger), leaf(warp_out)]),
        seq(vec![
            leaf(pick_nearest_enemy),
            ok(seq(vec![leaf(target_far_35), leaf(afterburner)])),
            sel(vec![
                seq(vec![not(leaf(target_in_line)), leaf(path_to_target)]),
                seq(vec![
                    leaf(compute_aim),
                    sel(vec![
                        seq(vec![leaf(more_energy_than_target), leaf(seek_aim)]),
                        seq(vec![
                            leaf(target_near_20),
                            not(leaf(energy_above_65)),
                            leaf(afterburner),
                            leaf(dodge_line_of_fire),
                        ]),
                        leaf(hover_leash),
                    ]),
                    ok(seq(vec![leaf(energy_above_90), leaf(fire_bullet_if_hits)])),
                    ok(sel(vec![
                        seq(vec![not(leaf(energy_above_65)), leaf(face_sideways)]),
                        leaf(face_aim),
                    ])),
                ]),
            ]),
        ]),
        leaf(roam),
    ])
}

/// [`pub_fighter`] with [`crate::king`]'s parts: the same while no round is
/// on.
fn king_fighter() -> Node {
    sel(vec![
        // Defence first: repel, or warp to our portal when we can't.
        seq(vec![leaf(danger), leaf(use_repel)]),
        seq(vec![
            leaf(danger),
            not(leaf(has_repel)),
            leaf(portal_laid),
            leaf(warp_out),
        ]),
        seq(vec![
            leaf(king::pick_enemy),
            ok(leaf(multifire_by_range)),
            ok(leaf(antiwarp_by_energy)),
            ok(leaf(lay_portal)),
            sel(vec![
                seq(vec![not(leaf(target_in_line)), leaf(path_to_target)]),
                seq(vec![
                    leaf(compute_aim),
                    par(vec![
                        seq(vec![leaf(king::king_distance), leaf(face_aim)]),
                        ok(seq(vec![
                            leaf(near_wall),
                            leaf(target_near_15),
                            leaf(use_burst),
                        ])),
                        ok(seq(vec![
                            leaf(energy_above_65),
                            leaf(target_near_10),
                            leaf(fire_bomb_if_hits),
                        ])),
                        ok(seq(vec![leaf(energy_above_30), leaf(fire_bullet_if_hits)])),
                    ]),
                ]),
            ]),
        ]),
        leaf(king::hunt),
        leaf(king::greens),
        leaf(roam),
    ])
}

/// [`duelist`] with [`crate::king`]'s parts.
fn king_duelist() -> Node {
    sel(vec![
        seq(vec![leaf(danger), leaf(warp_out)]),
        seq(vec![
            leaf(king::pick_enemy),
            ok(seq(vec![leaf(target_far_35), leaf(afterburner)])),
            sel(vec![
                seq(vec![not(leaf(target_in_line)), leaf(path_to_target)]),
                seq(vec![
                    leaf(compute_aim),
                    sel(vec![
                        leaf(king::stay_alive),
                        leaf(king::press_on),
                        seq(vec![leaf(more_energy_than_target), leaf(seek_aim)]),
                        seq(vec![
                            leaf(target_near_20),
                            not(leaf(energy_above_65)),
                            leaf(afterburner),
                            leaf(dodge_line_of_fire),
                        ]),
                        leaf(hover_leash),
                    ]),
                    ok(seq(vec![leaf(energy_above_90), leaf(fire_bullet_if_hits)])),
                    ok(sel(vec![
                        seq(vec![not(leaf(energy_above_65)), leaf(face_sideways)]),
                        leaf(face_aim),
                    ])),
                ]),
            ]),
        ]),
        leaf(king::hunt),
        leaf(roam),
    ])
}

fn turret() -> Node {
    seq(vec![
        leaf(hold_position),
        ok(seq(vec![
            leaf(pick_nearest_enemy),
            leaf(target_on_screen),
            leaf(compute_aim),
            leaf(face_aim),
            ok(leaf(fire_bullet_if_hits)),
            ok(leaf(fire_bomb_if_hits)),
        ])),
    ])
}

#[cfg(test)]
mod tests {
    #[test]
    fn base_duel_behaviours_parse_and_start_zero() {
        use crate::baseduel::ROLE_KEY;
        use crate::brain::Brain;
        use crate::skill::Skill;
        assert_eq!(
            Behaviour::parse("bd anchor"),
            Some(Behaviour::BaseDuelAnchor)
        );
        assert_eq!(
            Behaviour::parse("Base Duel rusher"),
            Some(Behaviour::BaseDuelRusher)
        );
        for b in [Behaviour::BaseDuelAnchor, Behaviour::BaseDuelRusher] {
            assert!(Behaviour::ALL.contains(&b));
            assert_eq!(b.zero_start(), None, "not a zero bot");
        }
        let anchor = Brain::new(Behaviour::BaseDuelAnchor, Skill::Normal, 1);
        assert!(anchor.zero.is_none());
        assert_eq!(anchor.duel.unwrap().bb.value::<i32>(ROLE_KEY), Some(1));
        let rusher = Brain::new(Behaviour::BaseDuelRusher, Skill::Normal, 1);
        assert_eq!(rusher.duel.unwrap().bb.value::<i32>(ROLE_KEY), Some(0));
    }

    use super::*;
    use crate::brain::{Brain, MapCache};
    use crate::perceive::tests::world_with;
    use crate::skill::Skill;
    use sim::greens::Green;
    use sim::settings::ShipKind;
    use sim::ship::Input;
    use sim::world::World;
    use sim::{UNITS_PER_PIXEL, UNITS_PER_TILE};

    /// Step `w` for `ticks`, player 0 driven by `brain`, everyone else by
    /// `others`. Returns player 0's position every tick.
    fn run(
        w: &mut World,
        brain: &mut Brain,
        cache: &mut MapCache,
        ticks: u32,
        others: Input,
    ) -> Vec<(i64, i64)> {
        let mut trail = Vec::new();
        for _ in 0..ticks {
            cache.searches = 0;
            let mut inputs = vec![others; w.players.len()];
            inputs[0] = brain.think(w, 0, cache);
            w.step(&inputs);
            trail.push((w.players[0].ship.x, w.players[0].ship.y));
        }
        trail
    }

    fn dist(a: (i64, i64), b: (i64, i64)) -> i64 {
        let (dx, dy) = ((a.0 - b.0) as i128, (a.1 - b.1) as i128);
        crate::maths::isqrt((dx * dx + dy * dy) as u128) as i64
    }

    fn pos(w: &World, id: usize) -> (i64, i64) {
        (w.players[id].ship.x, w.players[id].ship.y)
    }

    #[test]
    fn turret_holds_position() {
        let mut w = world_with(&[(0, (8000, 8000)), (1, (8160, 8000))]);
        let start = pos(&w, 0);
        let mut b = Brain::new(Behaviour::Turret, Skill::Normal, 1);
        let mut cache = MapCache::new();
        let circle = Input {
            forward: true,
            right: true,
            ..Input::NONE
        };
        let trail = run(&mut w, &mut b, &mut cache, 600, circle);
        for p in trail {
            assert!(
                dist(p, start) <= UNITS_PER_TILE,
                "turret drifted {} px",
                dist(p, start) / UNITS_PER_PIXEL
            );
        }
    }

    #[test]
    fn turret_takes_new_post_after_respawn() {
        let mut w = world_with(&[(0, (8000, 8000)), (1, (9000, 9000))]);
        let mut b = Brain::new(Behaviour::Turret, Skill::Normal, 1);
        let mut cache = MapCache::new();
        run(&mut w, &mut b, &mut cache, 10, Input::NONE);
        let old_post = b.bb.goal.unwrap();
        // Dies; the game brings it back at a random start spot.
        w.players[0].enter_delay = 5;
        run(&mut w, &mut b, &mut cache, 20, Input::NONE);
        assert!(w.players[0].in_game && !w.players[0].is_dead());
        let post = b.bb.goal.unwrap();
        assert_ne!(post, old_post, "the old post is forgotten");
        assert!(
            dist(post, pos(&w, 0)) <= UNITS_PER_TILE,
            "it holds its new spot"
        );
    }

    #[test]
    fn pub_fighter_goes_for_green_when_alone() {
        let mut w = world_with(&[(0, (8000, 8000))]);
        let (gx, gy) = (500 + 30, 500);
        w.greens.list.push(Green {
            x: gx,
            y: gy,
            px: gx * UNITS_PER_TILE,
            py: gy * UNITS_PER_TILE,
            prize_id: 1,
            remaining_ticks: 100_000,
            age_ticks: 0,
        });
        let g = (gx * UNITS_PER_TILE, gy * UNITS_PER_TILE);
        let before = dist(pos(&w, 0), g);
        let mut b = Brain::new(Behaviour::PubFighter, Skill::Normal, 1);
        let mut cache = MapCache::new();
        run(&mut w, &mut b, &mut cache, 500, Input::NONE);
        let picked = w.greens.list.is_empty();
        assert!(
            picked || dist(pos(&w, 0), g) < before / 2,
            "should close in on the green"
        );
    }

    #[test]
    fn pub_fighter_paths_around_wall_to_target() {
        // A wall between us, open at its ends.
        let mut w = world_with(&[(0, (510 * 16, 505 * 16)), (1, (540 * 16, 505 * 16))]);
        for y in 485..=525 {
            w.map.set(520, y, 1);
        }
        let mut b = Brain::new(Behaviour::PubFighter, Skill::Normal, 1);
        let mut cache = MapCache::new();
        let trail = run(&mut w, &mut b, &mut cache, 1500, Input::NONE);
        let crossed = trail.iter().any(|p| p.0 > 521 * UNITS_PER_TILE);
        assert!(crossed, "should find the way round the wall");
    }

    #[test]
    fn duelist_backs_off_when_low_and_close() {
        let mut w = world_with(&[(0, (8000, 8000)), (1, (8160, 8000))]);
        w.players[1].ship.rotation = 30_000; // facing us
        w.players[0].ship.energy = w.players[0].ship.max_energy * 40 / 100;
        let mut b = Brain::new(Behaviour::Duelist, Skill::Normal, 1);
        b.bb.target = Some(1);
        b.bb.target_seen_tick = w.tick;
        let mut cache = MapCache::new();
        let before = dist(pos(&w, 0), pos(&w, 1));
        run(&mut w, &mut b, &mut cache, 100, Input::NONE);
        assert!(dist(pos(&w, 0), pos(&w, 1)) > before, "should back off");
    }

    #[test]
    fn drops_target_that_left_or_died() {
        let mut w = world_with(&[(0, (8000, 8000)), (1, (8160, 8000))]);
        let mut b = Brain::new(Behaviour::PubFighter, Skill::Normal, 1);
        b.bb.target = Some(1);
        b.bb.target_seen_tick = w.tick;
        let mut cache = MapCache::new();
        w.remove_player(1);
        run(&mut w, &mut b, &mut cache, 1, Input::NONE);
        assert_eq!(b.bb.target, None);
        // Someone new takes the slot: not fought until seen for the delay.
        assert_eq!(w.add_player(ShipKind::Javelin, 1), 1);
        run(&mut w, &mut b, &mut cache, 1, Input::NONE); // it appears
        w.players[1].ship.x = 8160 * UNITS_PER_PIXEL;
        w.players[1].ship.y = 8000 * UNITS_PER_PIXEL;
        run(&mut w, &mut b, &mut cache, 2, Input::NONE);
        assert_eq!(b.bb.target, None);
        run(&mut w, &mut b, &mut cache, 60, Input::NONE);
        assert_eq!(b.bb.target, Some(1));
    }

    #[test]
    fn every_ship_runs_every_behaviour() {
        let mut cache = MapCache::new();
        for kind in ShipKind::ALL {
            for behaviour in Behaviour::ALL {
                let mut w = world_with(&[(0, (8000, 8000)), (1, (8300, 8100))]);
                w.change_ship(0, kind);
                let mut b = Brain::new(behaviour, Skill::Hard, 3);
                let wiggle = Input {
                    forward: true,
                    left: true,
                    bullet: true,
                    ..Input::NONE
                };
                run(&mut w, &mut b, &mut cache, 500, wiggle);
            }
        }
    }

    #[test]
    fn names_parse() {
        for b in Behaviour::ALL {
            assert_eq!(Behaviour::parse(b.name()), Some(b));
            assert!(!b.help().is_empty());
        }
        assert_eq!(Behaviour::parse("pub"), Some(Behaviour::PubFighter));
        assert_eq!(Behaviour::parse("DUEL"), Some(Behaviour::Duelist));
        assert_eq!(Behaviour::parse("turret"), Some(Behaviour::Turret));
        assert_eq!(Behaviour::parse("ninja"), None);
    }
}
