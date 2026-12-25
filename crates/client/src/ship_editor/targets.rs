//! The ship settings editor's targets: one ship per ship section of the
//! file, lined up along the arena's top wall facing the user, on the enemy
//! frequency. They stand still (default); in Return fire or Bots one
//! random target at a time fires back or flies out to dogfight, and when it
//! is killed it comes back to its spot and another is picked.

use super::arena_map::{target_spots, TARGET_ROTATION};
use crate::game::Game;
use sim::settings::ShipKind;
use sim::ship::Input;
use sim::world::Event;

/// What the targets do (owner, 2026-12-08: Still by default).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum TargetMode {
    #[default]
    Still,
    ReturnFire,
    Bots,
}

impl TargetMode {
    pub const ALL: [TargetMode; 3] = [TargetMode::Still, TargetMode::ReturnFire, TargetMode::Bots];

    pub fn label(self) -> &'static str {
        match self {
            TargetMode::Still => "Still",
            TargetMode::ReturnFire => "Return fire",
            TargetMode::Bots => "Bots",
        }
    }
}

/// A hit on a target, shown as a number rising from it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DamageNumber {
    pub player: u16,
    pub amount: u32,
    /// The game tick it happened on.
    pub tick: u64,
}

/// One target ship.
#[derive(Clone, Copy, Debug)]
pub struct Target {
    pub id: u16,
    pub kind: ShipKind,
    pub spot: (i64, i64),
    /// Stood at its spot since it last (re)entered.
    placed: bool,
}

/// How long a damage number shows (ticks).
pub const NUMBER_TICKS: u64 = 100;

pub struct Targets {
    mode: TargetMode,
    list: Vec<Target>,
    /// One brain per target, used in Bots mode.
    brains: Vec<bots::brain::Brain>,
    cache: bots::brain::MapCache,
    pub numbers: Vec<DamageNumber>,
    /// In Return fire and Bots, the one target (index into `list`) that
    /// fights; the others stand still (owner, 2026-12-08: all at once was
    /// impossible to survive).
    active: Option<usize>,
    /// The active target was killed: pick another once it is back.
    pick_after: Option<usize>,
    rng: sim::rng::VieRng,
}

impl Targets {
    /// A target for every ship section in the game's settings (the
    /// Nightwasp only if the file has a `[Nightwasp]`), on frequency 1.
    /// They enter on the next tick; [`Targets::after_frame`] puts them on
    /// their spots.
    pub fn spawn(game: &mut Game) -> Targets {
        let kinds: Vec<ShipKind> = ShipKind::ALL
            .into_iter()
            .filter(|k| game.cfg.has_section(k.section_name()))
            .collect();
        let spots = target_spots(kinds.len());
        let list: Vec<Target> = kinds
            .iter()
            .zip(spots)
            .map(|(&kind, spot)| Target {
                id: game.world.add_player(kind, 1),
                kind,
                spot,
                placed: false,
            })
            .collect();
        for t in &list {
            game.names.push((t.id, t.kind.section_name().to_owned()));
        }
        let names: Vec<&str> = list.iter().map(|t| t.kind.section_name()).collect();
        crate::freeze_log::event(format_args!("ship editor targets: {}", names.join(", ")));
        let brains = list
            .iter()
            .map(|t| {
                bots::brain::Brain::new(
                    bots::behaviours::Behaviour::PubFighter,
                    bots::skill::Skill::Normal,
                    t.id as i32 + 1,
                )
            })
            .collect();
        Targets {
            mode: TargetMode::Still,
            list,
            brains,
            cache: bots::brain::MapCache::new(),
            numbers: Vec::new(),
            active: None,
            pick_after: None,
            rng: sim::rng::VieRng::new(game.tick as i32 + 1),
        }
    }

    pub fn mode(&self) -> TargetMode {
        self.mode
    }

    /// Switch what the targets do; back to Still or Return fire, every
    /// target returns to its spot (with the warp flash).
    pub fn set_mode(&mut self, game: &mut Game, mode: TargetMode) {
        self.mode = mode;
        self.pick_after = None;
        self.active = None;
        // Everyone back on their spot; then one fights (not in Still).
        for t in &mut self.list {
            t.placed = false;
        }
        self.place(game);
        if mode != TargetMode::Still {
            self.pick(None);
        }
        crate::freeze_log::event(format_args!("ship editor targets {}", mode.label()));
    }

    /// The target firing back or flying as a bot right now.
    #[cfg(test)]
    pub fn active(&self) -> Option<u16> {
        self.active.map(|i| self.list[i].id)
    }

    /// Pick a random target to fight, other than `not` when there is a
    /// choice.
    fn pick(&mut self, not: Option<usize>) {
        let n = self.list.len();
        self.active = match n {
            0 => None,
            1 => Some(0),
            _ => {
                let choices: Vec<usize> = (0..n).filter(|&i| Some(i) != not).collect();
                Some(choices[self.rng.next() as usize % choices.len()])
            }
        };
        if let Some(i) = self.active {
            crate::freeze_log::event(format_args!(
                "ship editor target fighting: {}",
                self.list[i].kind.section_name()
            ));
        }
    }

    #[cfg(test)]
    pub fn ids(&self) -> Vec<u16> {
        self.list.iter().map(|t| t.id).collect()
    }

    #[cfg(test)]
    pub fn list(&self) -> &[Target] {
        &self.list
    }

    /// The targets' controls for this frame, into `game.scripted`.
    pub fn before_frame(&mut self, game: &mut Game) {
        let me = game.world.players.get(game.me as usize).map(|p| p.ship);
        let mut out = Vec::with_capacity(self.list.len());
        for (i, (t, brain)) in self.list.iter().zip(&mut self.brains).enumerate() {
            let fighting = self.active == Some(i);
            let input = match self.mode {
                _ if !fighting => Input::NONE,
                TargetMode::Still => Input::NONE,
                TargetMode::ReturnFire => match me {
                    Some(me) => aim(&game.world.players[t.id as usize].ship, &me),
                    None => Input::NONE,
                },
                TargetMode::Bots => brain.think(&game.world, t.id, &mut self.cache),
            };
            out.push((t.id, input));
        }
        game.scripted = out;
    }

    /// After the frame's ticks (before the effects take `game.events`):
    /// damage numbers for hits on targets, and targets that (re)entered put
    /// back on their spots unless they are flying as bots.
    pub fn after_frame(&mut self, game: &mut Game) {
        for e in &game.events {
            if let Event::Damaged { player, amount, .. } = *e {
                if self.list.iter().any(|t| t.id == player) {
                    self.numbers.push(DamageNumber {
                        player,
                        amount,
                        tick: game.tick,
                    });
                }
            }
        }
        let now = game.tick;
        self.numbers
            .retain(|n| now.saturating_sub(n.tick) < NUMBER_TICKS);
        for (i, t) in self.list.iter_mut().enumerate() {
            let p = &game.world.players[t.id as usize];
            if !p.in_game || p.is_dead() {
                t.placed = false;
                if self.active == Some(i) {
                    // Beaten: once it is back on its spot, another fights.
                    self.active = None;
                    self.pick_after = Some(i);
                }
            }
        }
        // Every mode: a target that (re)entered starts at its spot by the
        // wall (owner, 2026-12-08: in Bots too).
        self.place(game);
        if let Some(i) = self.pick_after {
            if self.list[i].placed && self.mode != TargetMode::Still {
                self.pick_after = None;
                self.pick(Some(i));
            }
        }
    }

    /// Warp every target that isn't on its spot yet (and can be) there,
    /// facing the user's spawn.
    fn place(&mut self, game: &mut Game) {
        for t in &mut self.list {
            let p = &game.world.players[t.id as usize];
            if t.placed || !p.in_game || p.is_dead() {
                continue;
            }
            game.world.warp_to_tile(t.id, t.spot.0, t.spot.1, true);
            game.world.players[t.id as usize].ship.rotation = TARGET_ROTATION;
            t.placed = true;
        }
    }
}

impl Targets {
    /// Over each living target: an energy bar (current / its maximum), and
    /// the damage numbers rising 24 pixels over their second and fading.
    /// `to_screen` turns world pixels into screen pixels.
    pub fn draw(
        &self,
        game: &Game,
        font: &crate::ui::BitmapFont,
        to_screen: impl Fn(f32, f32) -> (f32, f32),
    ) {
        use macroquad::prelude::*;
        let pos = |id: u16| {
            let s = game.world.players[id as usize].ship;
            to_screen(s.x as f32 / 1000.0, s.y as f32 / 1000.0)
        };
        for t in &self.list {
            let p = &game.world.players[t.id as usize];
            if !p.in_game || p.is_dead() {
                continue;
            }
            let (x, y) = pos(t.id);
            let full = p.ship.max_energy.max(1) as f32;
            let part = (p.ship.energy as f32 / full).clamp(0.0, 1.0);
            // Above the ship (its name tag is below).
            let (w, top) = (32.0, y - 22.0);
            draw_rectangle(x - w / 2.0 - 1.0, top - 1.0, w + 2.0, 5.0, BLACK);
            let colour = if part > 0.5 {
                GREEN
            } else if part > 0.25 {
                YELLOW
            } else {
                RED
            };
            draw_rectangle(x - w / 2.0, top, w * part, 3.0, colour);
        }
        for n in &self.numbers {
            let p = &game.world.players[n.player as usize];
            if !p.in_game {
                continue;
            }
            let age = game.tick.saturating_sub(n.tick) as f32 / NUMBER_TICKS as f32;
            let (x, y) = pos(n.player);
            let text = n.amount.to_string();
            let tx = x - text.len() as f32 * 4.0;
            font.draw_faded(
                &text,
                tx,
                y - 38.0 - 24.0 * age,
                crate::ui::TextColour::Yellow,
                1.0 - age,
            );
        }
    }
}

/// Return fire: turn toward `me` and hold the gun once roughly facing it.
fn aim(ship: &sim::ship::Ship, me: &sim::ship::Ship) -> Input {
    let (dx, dy) = ((me.x - ship.x) as f64, (me.y - ship.y) as f64);
    // Direction 0 is up, 10 right (40 to a turn).
    let angle = dx.atan2(-dy).rem_euclid(std::f64::consts::TAU);
    let want = (angle / std::f64::consts::TAU * 40.0).round() as i64 % 40;
    let diff = (want - ship.direction() as i64).rem_euclid(40);
    Input {
        right: (2..20).contains(&diff),
        left: (20..39).contains(&diff),
        bullet: diff <= 1 || diff == 39,
        ..Input::NONE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SVS: &str = include_str!("../../../../assets/ships/svs.conf");

    /// One frame of one tick, as the game screen does it.
    fn frame(t: &mut Targets, g: &mut Game) {
        t.before_frame(g);
        g.run_tick(Input::NONE);
        t.after_frame(g);
        g.events.clear(); // combat takes them each frame
    }

    fn at_spot(g: &Game, t: &Target) -> bool {
        let s = g.world.players[t.id as usize].ship;
        let (tx, ty) = (s.x / sim::UNITS_PER_TILE, s.y / sim::UNITS_PER_TILE);
        (tx - t.spot.0).abs() <= 1 && (ty - t.spot.1).abs() <= 1
    }

    fn setup(text: &str) -> (Game, Targets) {
        let mut g = Game::preview(text, ShipKind::Warbird);
        let mut t = Targets::spawn(&mut g);
        for _ in 0..20 {
            frame(&mut t, &mut g);
        }
        (g, t)
    }

    #[test]
    fn one_target_per_ship_section() {
        let (g, t) = setup(SVS);
        let kinds: Vec<_> = t.list().iter().map(|t| t.kind).collect();
        assert_eq!(
            kinds,
            ShipKind::ALL[..8].to_vec(),
            "svs.conf has no [Nightwasp]"
        );
        assert!(t
            .list()
            .iter()
            .all(|x| g.world.players[x.id as usize].frequency == 1));
        assert!(t.list().iter().all(|x| at_spot(&g, x)));
        let s = g.world.players[t.ids()[0] as usize].ship;
        assert_eq!(s.rotation, TARGET_ROTATION);
        assert_eq!(g.player_name(t.ids()[0]), "Warbird");
        assert_eq!(g.player_name(t.ids()[7]), "Shark");
        assert_eq!(g.player_name(g.me), "You");
        let (_, t) = setup("[Warbird]\nMaximumSpeed=3000\n[Shark]\nMaximumSpeed=3000\n");
        let kinds: Vec<_> = t.list().iter().map(|t| t.kind).collect();
        assert_eq!(kinds, [ShipKind::Warbird, ShipKind::Shark]);
        let (_, t) = setup("[Nightwasp]\nMaximumSpeed=3000\n");
        assert_eq!(t.list()[0].kind, ShipKind::Nightwasp);
    }

    #[test]
    fn still_targets_never_move_or_shoot() {
        let (mut g, mut t) = setup(SVS);
        assert_eq!(t.mode(), TargetMode::Still);
        for _ in 0..300 {
            frame(&mut t, &mut g);
        }
        assert!(t.list().iter().all(|x| at_spot(&g, x)));
        let ids = t.ids();
        assert!(g.world.weapons.list.iter().all(|w| !ids.contains(&w.owner)));
    }

    #[test]
    fn return_fire_shoots_at_you() {
        let (mut g, mut t) = setup(SVS);
        t.set_mode(&mut g, TargetMode::ReturnFire);
        let ids = t.ids();
        let mut fired = false;
        for _ in 0..300 {
            frame(&mut t, &mut g);
            fired |= g.world.weapons.list.iter().any(|w| ids.contains(&w.owner));
        }
        assert!(fired);
        assert!(
            t.list().iter().all(|x| at_spot(&g, x)),
            "they stay in place"
        );
    }

    /// Weapon owners among the targets right now.
    fn shooters(g: &Game, t: &Targets) -> std::collections::HashSet<u16> {
        let ids = t.ids();
        g.world
            .weapons
            .list
            .iter()
            .map(|w| w.owner)
            .filter(|o| ids.contains(o))
            .collect()
    }

    /// Kill the active target and run until it is back; returns it.
    fn kill_active(g: &mut Game, t: &mut Targets) -> Target {
        let id = t.active().expect("a target is active");
        let target = *t.list().iter().find(|x| x.id == id).unwrap();
        g.world.kill(id as usize, g.me);
        for _ in 0..2000 {
            frame(t, g);
            let p = &g.world.players[id as usize];
            if p.in_game && !p.is_dead() {
                return target;
            }
        }
        panic!("never came back");
    }

    #[test]
    fn return_fire_one_at_a_time() {
        let (mut g, mut t) = setup(SVS);
        t.set_mode(&mut g, TargetMode::ReturnFire);
        let first = t.active().expect("one target picked");
        let mut fired = std::collections::HashSet::new();
        for _ in 0..300 {
            frame(&mut t, &mut g);
            fired.extend(shooters(&g, &t));
        }
        assert_eq!(
            fired.into_iter().collect::<Vec<_>>(),
            [first],
            "only the picked one fires"
        );
        // Killed: back at its spot, and another one is picked.
        let killed = kill_active(&mut g, &mut t);
        assert!(at_spot(&g, &killed));
        let next = t.active().expect("a new one picked");
        assert_ne!(next, killed.id);
    }

    #[test]
    fn bots_one_at_a_time() {
        let (mut g, mut t) = setup(SVS);
        t.set_mode(&mut g, TargetMode::Bots);
        let first = t.active().expect("one target picked");
        for _ in 0..500 {
            frame(&mut t, &mut g);
        }
        let away: Vec<u16> = t
            .list()
            .iter()
            .filter(|x| !at_spot(&g, x))
            .map(|x| x.id)
            .collect();
        assert_eq!(away, [first], "only the picked one leaves its spot");
        // Killed: back at its spot (not the spawn point), another one goes.
        let killed = kill_active(&mut g, &mut t);
        assert!(at_spot(&g, &killed));
        let next = t.active().expect("a new one picked");
        assert_ne!(next, killed.id);
        assert!(t.list().iter().all(|x| x.id == next || at_spot(&g, x)));
    }

    #[test]
    fn still_has_no_active_target() {
        let (mut g, mut t) = setup(SVS);
        assert_eq!(t.active(), None);
        t.set_mode(&mut g, TargetMode::Bots);
        t.set_mode(&mut g, TargetMode::Still);
        assert_eq!(t.active(), None);
    }

    #[test]
    fn hits_make_numbers() {
        let (mut g, mut t) = setup(SVS);
        let id = t.ids()[2];
        g.events.push(Event::Damaged {
            player: id,
            bomb: false,
            amount: 37,
            by: 0,
            weapon: sim::weapon::Class::Bullet,
        });
        g.events.push(Event::Damaged {
            player: g.me,
            bomb: false,
            amount: 5,
            by: 0,
            weapon: sim::weapon::Class::Bullet,
        });
        t.after_frame(&mut g);
        assert_eq!(t.numbers.len(), 1);
        assert_eq!((t.numbers[0].player, t.numbers[0].amount), (id, 37));
        // Numbers go after a second.
        for _ in 0..120 {
            frame(&mut t, &mut g);
        }
        assert!(t.numbers.is_empty());
    }

    #[test]
    fn dead_targets_come_back_to_their_spot() {
        let (mut g, mut t) = setup(SVS);
        let target = t.list()[3];
        g.world.kill(target.id as usize, g.me);
        let mut back = false;
        for _ in 0..2000 {
            frame(&mut t, &mut g);
            let p = &g.world.players[target.id as usize];
            if p.in_game && !p.is_dead() && at_spot(&g, &target) {
                back = true;
                break;
            }
        }
        assert!(back);
    }

    #[test]
    fn bots_then_still_returns_to_the_wall() {
        let (mut g, mut t) = setup(SVS);
        t.set_mode(&mut g, TargetMode::Bots);
        for _ in 0..500 {
            frame(&mut t, &mut g);
        }
        assert!(!t.list().iter().all(|x| at_spot(&g, x)), "bots fly away");
        t.set_mode(&mut g, TargetMode::Still);
        for _ in 0..5 {
            frame(&mut t, &mut g);
        }
        assert!(t.list().iter().all(|x| at_spot(&g, x)));
    }

    #[test]
    fn labels() {
        let l: Vec<_> = TargetMode::ALL.iter().map(|m| m.label()).collect();
        assert_eq!(l, ["Still", "Return fire", "Bots"]);
    }
}
