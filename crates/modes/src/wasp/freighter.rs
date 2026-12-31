//! The freighter: follows its track, pushed by whoever is docked. Each
//! team's dock is at the end away from its finish line, so that a docked ship
//! really pushes; the enemy's dock is the nose. Whoever docks there blocks it,
//! and burns up, unless the pusher is killed first: then he pushes.

use super::station::Gear;
use super::track::Track;
use super::{alive, free_worker, place, PIXEL, TILE, WORKER};
use sim::duty::Hold;
use sim::trig::scaled;
use sim::world::{Event, World};

/// Half its length and width.
pub const HALF_LONG: i64 = 7 * TILE;
pub const HALF_WIDE: i64 = 5 * TILE / 2;
/// A docked ship's middle from the freighter's.
const DOCK: i64 = HALF_LONG + TILE;
/// A dock catches a worker this near.
const CATCH: i64 = 3 * TILE / 2;
/// Ticks: burning up (sooner with a speed pusher), cooling down, and how long
/// a dock leaves a released ship alone.
pub const BURN: u32 = 460;
pub const BURN_SPEED: u32 = 330;
pub const COOL: u32 = 100;
const REFUSE: u32 = 100;
/// A speed pusher is this much faster, in per cent.
const FASTER: i64 = 135;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Empty,
    /// By this team.
    Pushed(u16),
    /// `heat`: thousandths of the way to blowing up.
    Blocked { pusher: u16, ticks: u32, heat: u32 },
    /// This team's ship was saved, cools down from `from` thousandths, and
    /// pushes then.
    Cooling { team: u16, left: u32, from: u32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FreighterNews {
    Docked(u16),
    Released(u16),
    Blocked(u16),
    Saved(u16),
    Burnt(u16),
    /// This team's finish line is reached.
    Finished(u16),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Freighter {
    /// Its middle on the track, from freq 0's finish.
    pub along: i64,
    /// Who is docked, by team.
    pub dock: [Option<u16>; 2],
    pub state: State,
    /// Whom the docks leave alone, and for how many ticks.
    refuses: Vec<(u16, u32)>,
    /// What is left of the last tick's way, in 1/`push ticks` units.
    pub(super) rest: i64,
}

impl Freighter {
    pub fn new(t: &Track) -> Freighter {
        Freighter {
            along: t.length / 2,
            ..Default::default()
        }
    }

    /// Where team `team`'s docked ship is: behind, facing its finish line.
    pub fn dock_place(&self, t: &Track, team: u16) -> Hold {
        let (x, y) = t.at(self.along);
        let to_freq1 = u32::from(t.facing(self.along));
        let ahead = if team == 1 {
            to_freq1
        } else {
            (to_freq1 + 20) % 40
        };
        let (dx, dy) = scaled(ahead, 1000);
        Hold {
            x: x - dx * DOCK / 1000,
            y: y - dy * DOCK / 1000,
            direction: ahead as u8,
        }
    }

    /// How hot team `team`'s docked ship is, in thousandths.
    pub fn heat(&self, team: u16) -> u32 {
        match self.state {
            State::Blocked { pusher, heat, .. } if pusher != team => heat,
            State::Cooling {
                team: t,
                left,
                from,
            } if t == team => from * left / COOL,
            _ => 0,
        }
    }

    pub fn tick(
        &mut self,
        world: &mut World,
        t: &Track,
        gear: &[Gear],
        push_time: u32,
    ) -> Vec<FreighterNews> {
        let mut out = Vec::new();
        for r in &mut self.refuses {
            r.1 -= 1;
        }
        self.refuses.retain(|r| r.1 > 0);
        // Who isn't there any more. (His dock stays empty for this tick, or
        // somebody waiting beside it would take over his part.)
        let mut gone = [false; 2];
        for f in 0..2u16 {
            if let Some(id) = self.dock[f as usize] {
                let p = &world.players[id as usize];
                if !alive(world, id) || p.kind != WORKER || p.frequency != f || p.spectating {
                    self.dock[f as usize] = None;
                    gone[f as usize] = true;
                    if let Some(d) = world.duty_mut(id) {
                        d.hold = None;
                    }
                }
            }
        }
        // Letting go: only the one who pushes unblocked.
        if let State::Pushed(f) = self.state {
            if let Some(id) = self.dock[f as usize] {
                if world.events.contains(&Event::Trigger {
                    player: id,
                    pressed: true,
                }) {
                    self.dock[f as usize] = None;
                    self.refuses.push((id, REFUSE));
                    let back = self.dock_place(t, f);
                    if let Some(d) = world.duty_mut(id) {
                        d.hold = None;
                    }
                    let (vx, vy) = scaled((u32::from(back.direction) + 20) % 40, 1200);
                    let ship = &mut world.players[id as usize].ship;
                    (ship.vx, ship.vy) = (vx, vy);
                    out.push(FreighterNews::Released(id));
                }
            }
        }
        // New ones. When both dock at once, the tick decides who pushes.
        let first = (world.tick % 2) as u16;
        for f in [first, 1 - first] {
            if self.dock[f as usize].is_some() || gone[f as usize] {
                continue;
            }
            let at = self.dock_place(t, f);
            let near = (0..world.players.len() as u16)
                .filter(|&id| free_worker(world, id, f) && !self.refuses.iter().any(|r| r.0 == id))
                .filter_map(|id| {
                    let (x, y) = place(world, id);
                    let d = (x - at.x).pow(2) + (y - at.y).pow(2);
                    (d <= CATCH * CATCH).then_some((d, id))
                })
                .min();
            if let Some((_, id)) = near {
                self.dock[f as usize] = Some(id);
                out.push(FreighterNews::Docked(id));
            }
        }
        self.decide(world, gear, first, &mut out);
        if let State::Pushed(f) = self.state {
            self.push(t, f, gear, push_time, &mut out);
        }
        for f in 0..2u16 {
            if let Some(id) = self.dock[f as usize] {
                let hold = self.dock_place(t, f);
                if let Some(d) = world.duty_mut(id) {
                    d.hold = Some(hold);
                }
            }
        }
        out
    }

    /// A computer that only watches: it goes on until the host says more.
    pub fn watch(&mut self, t: &Track, gear: &[Gear], push_time: u32) {
        match &mut self.state {
            State::Pushed(f) => {
                let f = *f;
                self.push(t, f, gear, push_time, &mut Vec::new());
            }
            State::Blocked {
                pusher,
                ticks,
                heat,
            } => {
                let fast = self.dock[*pusher as usize]
                    .and_then(|p| gear.get(p as usize))
                    .is_some_and(|g| g.speed);
                let long = if fast { BURN_SPEED } else { BURN };
                *ticks = (*ticks + 1).min(long);
                *heat = *ticks * 1000 / long;
            }
            State::Cooling { left, .. } => *left = (*left - 1).max(1),
            State::Empty => {}
        }
    }

    fn decide(
        &mut self,
        world: &mut World,
        gear: &[Gear],
        first: u16,
        out: &mut Vec<FreighterNews>,
    ) {
        let there = |f: u16, dock: &[Option<u16>; 2]| dock[f as usize].is_some();
        let block = |pusher: u16| State::Blocked {
            pusher,
            ticks: 0,
            heat: 0,
        };
        let alone = |dock: &[Option<u16>; 2]| match dock {
            [None, None] => State::Empty,
            [Some(_), None] => State::Pushed(0),
            [None, Some(_)] => State::Pushed(1),
            [Some(_), Some(_)] => block(first),
        };
        let before = self.state;
        self.state = match self.state {
            State::Empty => alone(&self.dock),
            State::Pushed(f) if there(f, &self.dock) && there(1 - f, &self.dock) => block(f),
            State::Pushed(_) => alone(&self.dock),
            State::Blocked { pusher, heat, .. } if !there(pusher, &self.dock) => {
                match self.dock[1 - pusher as usize] {
                    Some(id) => {
                        out.push(FreighterNews::Saved(id));
                        State::Cooling {
                            team: 1 - pusher,
                            left: COOL,
                            from: heat,
                        }
                    }
                    None => State::Empty,
                }
            }
            State::Blocked { pusher, ticks, .. } => match self.dock[1 - pusher as usize] {
                None => State::Pushed(pusher),
                Some(id) => {
                    let fast = self.dock[pusher as usize]
                        .and_then(|p| gear.get(p as usize))
                        .is_some_and(|g| g.speed);
                    let long = if fast { BURN_SPEED } else { BURN };
                    if ticks + 1 >= long {
                        self.dock[1 - pusher as usize] = None;
                        // (Somebody else's computer needs a moment for it.)
                        self.refuses.push((id, REFUSE));
                        world.doom(id);
                        out.push(FreighterNews::Burnt(id));
                        State::Pushed(pusher)
                    } else {
                        State::Blocked {
                            pusher,
                            ticks: ticks + 1,
                            heat: (ticks + 1) * 1000 / long,
                        }
                    }
                }
            },
            State::Cooling { team, .. } if !there(team, &self.dock) => alone(&self.dock),
            // The other team docked again: he is the blocker now.
            State::Cooling { team, .. } if there(1 - team, &self.dock) => block(team),
            State::Cooling { team, left: 1, .. } => State::Pushed(team),
            State::Cooling { team, left, from } => State::Cooling {
                team,
                left: left - 1,
                from,
            },
        };
        let blocked = |s: State| matches!(s, State::Blocked { .. });
        if let State::Blocked { pusher, .. } = self.state {
            if !blocked(before) {
                if let Some(id) = self.dock[1 - pusher as usize] {
                    out.push(FreighterNews::Blocked(id));
                }
            }
        }
    }

    fn push(
        &mut self,
        t: &Track,
        f: u16,
        gear: &[Gear],
        push_time: u32,
        out: &mut Vec<FreighterNews>,
    ) {
        let fast = self.dock[f as usize]
            .and_then(|p| gear.get(p as usize))
            .is_some_and(|g| g.speed);
        // From the middle until the nose is at the line.
        let way = (t.length / 2 - HALF_LONG).max(TILE);
        let ticks = i64::from(push_time.max(1)) * 100 * 100;
        let go = way * if fast { FASTER } else { 100 } + self.rest;
        self.rest = go % ticks;
        let go = go / ticks;
        self.along += if f == 1 { go } else { -go };
        let there = if f == 1 {
            self.along >= t.length - HALF_LONG
        } else {
            self.along <= HALF_LONG
        };
        if there {
            self.along = self.along.clamp(HALF_LONG, t.length - HALF_LONG);
            out.push(FreighterNews::Finished(f));
        }
    }
}

/// How far a ship is from the freighter's middle, for pictures and bots.
pub fn distance(f: &Freighter, t: &Track, at: (i64, i64)) -> i64 {
    let (x, y) = t.at(f.along);
    (x - at.0).abs().max((y - at.1).abs()) / PIXEL
}

#[cfg(test)]
mod tests {
    use super::super::scan::Layout;
    use super::super::testing::*;
    use super::*;
    use sim::settings::ShipKind;

    struct Test {
        w: World,
        l: Layout,
        f: Freighter,
        g: Vec<Gear>,
    }
    fn begin() -> Test {
        let (w, l) = arena(&[
            (0, WORKER, 50, 100),
            (1, WORKER, 70, 100),
            (0, WORKER, 50, 110),
            (1, WORKER, 70, 110),
        ]);
        let f = Freighter::new(&l.track);
        Test {
            w,
            l,
            f,
            g: vec![Gear::default(); 4],
        }
    }
    impl Test {
        fn run(&mut self, n: u32, keys: &[u16]) -> Vec<FreighterNews> {
            let mut out = Vec::new();
            for _ in 0..n {
                step(&mut self.w, keys);
                out.extend(self.f.tick(&mut self.w, &self.l.track, &self.g, 75));
            }
            out
        }
        fn dock(&mut self, id: u16) {
            let h = self
                .f
                .dock_place(&self.l.track, self.w.players[id as usize].frequency);
            let s = &mut self.w.players[id as usize].ship;
            (s.x, s.y, s.vx, s.vy) = (h.x, h.y, 0, 0);
        }
    }
    use FreighterNews::*;

    #[test]
    fn the_dock_is_at_the_end_away_from_his_finish_facing_it() {
        let t = begin();
        let mid = t.l.track.length / 2 + 20 * TILE + TILE / 2;
        let (a, b) = (t.f.dock_place(&t.l.track, 0), t.f.dock_place(&t.l.track, 1));
        // Freq 0's finish is on the left: its ship is on the right, facing left.
        assert_eq!((a.x - mid, a.direction), (8 * TILE, 30));
        assert_eq!((b.x - mid, b.direction), (-8 * TILE, 10));
    }

    #[test]
    fn a_docked_worker_pushes_to_his_own_finish() {
        for (id, speed, want) in [(0, false, 7500), (1, false, 7500), (0, true, 5556)] {
            let mut t = begin();
            t.g[id as usize].speed = speed;
            t.dock(id);
            assert_eq!(t.run(1, &[]), vec![Docked(id)]);
            let start = t.f.along;
            let mut n = 1;
            let team = id;
            while !t.run(1, &[]).contains(&Finished(team)) {
                n += 1;
                assert!(n < 9000);
            }
            assert!((n as i64 - want).abs() <= want / 100, "{n}");
            assert_eq!(t.f.along < start, team == 0);
            // The ship came along.
            let h = t.f.dock_place(&t.l.track, team);
            let (x, y) = place(&t.w, id);
            assert!((x - h.x).abs() < 200 && y == h.y);
        }
    }

    #[test]
    fn ctrl_lets_go_and_fires_nothing() {
        let mut t = begin();
        t.dock(0);
        // Held while docking: nothing happens until it is pressed anew.
        t.run(1, &[0]);
        assert!(t.run(20, &[0]).is_empty());
        t.run(1, &[]);
        assert_eq!(t.run(1, &[0]), vec![Released(0)]);
        assert!(t.w.weapons.list.is_empty());
        assert_eq!(t.f.state, State::Empty);
        let at = t.f.along;
        // Not caught again for a second, though he is put right there.
        for _ in 0..98 {
            t.dock(0);
            assert!(t.run(1, &[]).is_empty());
        }
        assert_eq!(t.f.along, at);
        t.dock(0);
        t.run(1, &[]);
        t.dock(0);
        t.run(1, &[]);
        assert_eq!(t.f.dock[0], Some(0));
    }

    #[test]
    fn only_workers_dock_in_their_own_dock() {
        let mut t = begin();
        let h = t.f.dock_place(&t.l.track, 1);
        let s = &mut t.w.players[0].ship;
        (s.x, s.y) = (h.x, h.y);
        assert!(t.run(3, &[]).is_empty());
        t.w.refit(0, ShipKind::Lancaster);
        t.dock(0);
        assert!(t.run(3, &[]).is_empty());
    }

    /// Owner, 2026-12-30: the hull stays open, so that a queen can dash through
    /// it at whoever is docked, as at the snail's rider in KQB.
    #[test]
    fn a_queen_dashes_through_the_hull_and_kills_who_is_docked() {
        let mut t = begin();
        t.dock(0);
        t.run(1, &[]);
        t.w.refit(3, crate::wasp::QUEEN);
        // On the hull, five tiles in front of him, facing him.
        let h = t.f.dock_place(&t.l.track, 0);
        let s = &mut t.w.players[3].ship;
        (s.x, s.y, s.vx, s.vy) = (h.x - 7 * TILE, h.y, 0, 0);
        s.rotation = 10_000;
        assert!(t.w.strike(3, sim::duty::StrikeKind::Dash, 0));
        t.run(30, &[]);
        assert!(t.w.players[0].is_dead());
        let x = place(&t.w, 3).0;
        assert!(x > h.x - 2 * TILE, "{} tiles short", (h.x - x) / TILE);
    }

    /// Team 0 pushes, team 1 blocks since `n` ticks.
    fn blocked(n: u32) -> Test {
        let mut t = begin();
        t.dock(0);
        t.run(10, &[]);
        t.dock(1);
        assert_eq!(t.run(1, &[]), vec![Docked(1), Blocked(1)]);
        t.run(n, &[]);
        t
    }

    #[test]
    fn blocking_stops_it_and_burns_the_blocker() {
        let mut t = blocked(0);
        let at = t.f.along;
        assert!(t.run(459, &[]).is_empty());
        assert_eq!(t.f.along, at);
        assert_eq!(t.f.heat(1), 459 * 1000 / 460);
        assert_eq!(t.f.heat(0), 0);
        assert_eq!(t.run(1, &[]), vec![Burnt(1)]);
        assert!(t.w.players[1].is_dead());
        t.run(100, &[]);
        assert!(t.f.along < at);
    }

    #[test]
    fn a_speed_pusher_burns_him_sooner() {
        let mut t = blocked(0);
        t.g[0].speed = true;
        assert!(t.run(329, &[]).is_empty());
        assert_eq!(t.run(1, &[]), vec![Burnt(1)]);
    }

    #[test]
    fn nobody_lets_go_while_blocked() {
        let mut t = blocked(5);
        assert!(t.run(1, &[0, 1]).is_empty());
        assert_eq!(t.f.dock, [Some(0), Some(1)]);
    }

    #[test]
    fn killing_the_pusher_saves_the_blocker() {
        let mut t = blocked(458);
        let at = t.f.along;
        t.w.kill(0, 1);
        assert_eq!(t.run(1, &[]), vec![Saved(1)]);
        let hot = t.f.heat(1);
        assert!(hot > 900);
        assert!(t.run(50, &[]).is_empty());
        assert!(t.f.heat(1) < hot * 6 / 10);
        assert_eq!(t.f.along, at);
        t.run(150, &[]);
        assert_eq!(t.f.state, State::Pushed(1));
        assert_eq!(t.f.heat(1), 0);
        assert!(t.f.along > at);
        assert!(alive(&t.w, 1));
    }

    #[test]
    fn a_waiting_team_mate_changes_nothing_for_who_was_there() {
        // The pusher dies while his mate hovers at the dock: the blocker is
        // saved, and the mate is the new blocker, cold.
        let mut t = blocked(300);
        t.dock(2);
        t.w.kill(0, 1);
        assert_eq!(t.run(1, &[]), vec![Saved(1)]);
        assert_eq!(t.run(1, &[]), vec![Docked(2), Blocked(2)]);
        assert_eq!((t.f.heat(0), t.f.heat(1)), (0, 0));
        assert!(matches!(t.f.state, State::Blocked { pusher: 1, .. }));
        // The same with the blocker: his mate starts cold.
        let mut t = blocked(300);
        t.dock(3);
        t.w.kill(1, 0);
        t.run(3, &[]);
        assert_eq!(t.f.dock, [Some(0), Some(3)]);
        assert!(t.f.heat(1) < 20, "{}", t.f.heat(1));
    }

    #[test]
    fn a_new_ship_in_the_other_dock_burns_from_the_start() {
        for wait in [20, 300] {
            let mut t = blocked(300);
            t.w.kill(0, 1);
            t.run(wait, &[]);
            t.dock(2);
            assert_eq!(t.run(1, &[]), vec![Docked(2), Blocked(2)]);
            assert_eq!((t.f.heat(1), t.f.heat(0)), (0, 0));
            t.run(459, &[]);
            assert_eq!(t.run(1, &[]), vec![Burnt(2)]);
        }
    }

    #[test]
    fn killing_the_blocker_ends_it_at_once() {
        let mut t = blocked(100);
        let at = t.f.along;
        t.w.kill(1, 0);
        t.run(30, &[]);
        assert_eq!(t.f.state, State::Pushed(0));
        assert!(t.f.along < at);
    }

    #[test]
    fn both_dead_in_one_tick_leaves_it_empty() {
        let mut t = blocked(100);
        t.w.kill(1, 0);
        t.w.kill(0, 1);
        assert!(t.run(30, &[]).is_empty());
        assert_eq!((t.f.state, t.f.dock), (State::Empty, [None, None]));
    }

    #[test]
    fn leaving_or_changing_ship_frees_the_dock() {
        for what in 0..4 {
            let mut t = begin();
            t.dock(0);
            t.run(5, &[]);
            match what {
                0 => t.w.remove_player(0),
                1 => t.w.spectate(0, true),
                2 => t.w.change_ship(0, ShipKind::Shark),
                _ => t.w.change_frequency(0, 1),
            }
            t.run(1, &[]);
            assert_eq!(t.f.state, State::Empty, "{what}");
            assert!(!t.w.duty(0).is_some_and(|d| d.hold.is_some()));
        }
    }

    #[test]
    fn both_docking_in_one_tick_one_pushes() {
        let play = || {
            let mut t = begin();
            t.dock(0);
            t.dock(1);
            t.run(1, &[]);
            t.f.state
        };
        assert!(matches!(play(), State::Blocked { .. }));
        assert_eq!(play(), play());
    }

    #[test]
    fn it_follows_a_bend_and_the_docks_turn_with_it() {
        let mut tiles: Vec<(i64, i64)> = (20..=60).map(|x| (x, 50)).collect();
        tiles.extend((51..=90).map(|y| (60, y)));
        let t = super::super::track::find(&tiles, &[(19, 50)], &[(60, 91)]).unwrap();
        let f = Freighter {
            along: 60 * TILE,
            ..Freighter::new(&t)
        };
        let h = f.dock_place(&t, 1);
        assert_eq!(h.direction, 20);
        assert_eq!(f.dock_place(&t, 0).direction, 0);
        assert!(h.y < t.at(f.along).1);
    }
}
