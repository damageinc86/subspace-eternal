//! Weapons on screen: the weapon keys, weapons in flight, explosions and
//! trails, bricks, the portal, the item and weapon indicators down the
//! screen edges, and the sounds of it all.
//!
//! Pictures, frames and timings follow nullspace-rs (`game_scene.rs`
//! `render_weapons`, `render_trails`, `render_explosions`;
//! `ship_controller.rs` `render_icons`), read for the rules only; sounds
//! follow plushmonkey's nullspace (MIT) and zubspace (MIT).

use crate::art::{animation_frame, Art, Effect};
use crate::chat::{Chat, Kind};
use crate::game::Game;
use crate::sound::{Sfx, Sounds};
use crate::{draw_effect, draw_sub, text, to_screen};
use macroquad::prelude::*;
use sim::settings::ShipKind;
use sim::ship::{flags, Input};
use sim::weapon::{RadarDot, WeaponKind};
use sim::world::Event;

fn eidx(e: Effect) -> usize {
    Effect::ALL.iter().position(|x| *x == e).unwrap()
}

/// A one-off animation at a place in the world.
struct Anim {
    effect: Effect,
    first: u32,
    frames: u32,
    /// Ticks for the whole animation.
    duration: u32,
    /// World pixels (centre).
    x: f32,
    y: f32,
    start: u64,
    /// Drawn over ships (explosions) or under them (trails).
    over: bool,
}

/// One puff of engine exhaust or rocket flame (nullspace-rs `exhaust.rs`).
struct Puff {
    /// Centre, world pixels.
    x: f32,
    y: f32,
    /// Velocity, pixels per tick (slows to a stop in the first 10 ticks).
    vx: f32,
    vy: f32,
    /// Ship heading when dropped (unit vector).
    hx: f32,
    hy: f32,
    /// The push away from the ship, pixels per tick.
    tx: f32,
    ty: f32,
    rocket: bool,
    remaining: u32,
}

/// Exhaust timings: 19 frames, 2 ticks each; puffs move for 10 ticks.
pub(crate) const PUFF_TICKS_PER_FRAME: u32 = 2;
pub(crate) const PUFF_DURATION: u32 = 19 * PUFF_TICKS_PER_FRAME;
pub(crate) const PUFF_MOVE: u32 = PUFF_TICKS_PER_FRAME * 5;
/// A new puff at most every 8 ticks.
pub(crate) const PUFF_COOLDOWN: u32 = 8;

/// Explosions, trails and short effects, plus what events sound like.
#[derive(Default)]
pub struct Effects {
    anims: Vec<Anim>,
    puffs: Vec<Puff>,
    puff_cooldown: u32,
    last_tick: u64,
    /// Tick our last bomb was fired (bomb flash).
    bomb_flash: Option<u64>,
    /// Tick our rocket started (ignition sound, then the sustain loop).
    rocket_start: Option<u64>,
    /// Tick a bomb last hurt us (camera shake for `JitterTime`).
    jitter_start: Option<u64>,
    /// Bombs that went off lately, for the radar: where (pixels), and the
    /// tick their dot goes.
    blasts: Vec<((i64, i64), u64)>,
}

/// Camera shake after bomb damage (C nullspace `Game::Update`): for
/// `JitterTime` ticks the view wobbles by up to `JitterTime / 100` tiles
/// (at most 2), fading out, `sin(tick x 0.75)` across and `sin(tick x 0.63)`
/// down. Returns the offset in pixels.
pub fn jitter_offset(tick: u64, start: u64, jitter_time: i16) -> (f32, f32) {
    let total = jitter_time as f32;
    let elapsed = tick.saturating_sub(start) as f32;
    if total <= 0.0 || elapsed >= total {
        return (0.0, 0.0);
    }
    let strength = (total - elapsed) / total;
    let reach = (total / 100.0).min(2.0) * 16.0;
    let t = tick as f32;
    (
        (t * 0.75).sin() * strength * reach,
        (t * 0.63).sin() * strength * reach,
    )
}

/// The picture (effect, frame count, ticks) and sound of a weapon going
/// off: bullets and shrapnel `explode0`, bombs `explode2`, EMP bombs the
/// purple `empburst`; other weapons show nothing.
fn explosion_look(kind: &WeaponKind) -> Option<(Effect, u32, u32, Sfx)> {
    match kind {
        WeaponKind::Bullet(_) | WeaponKind::BouncingBullet(_) | WeaponKind::Shrapnel { .. } => {
            Some((Effect::BulletExplosion, 7, 7 * 6, Sfx::Explode0))
        }
        WeaponKind::Bomb(b) | WeaponKind::ProximityBomb(b) | WeaponKind::Thor(b) => {
            if b.emp {
                Some((Effect::EmpExplosion, 10, 40, Sfx::EbombEx))
            } else {
                Some((Effect::BombExplosion, 44, 44 * 3, Sfx::Explode2))
            }
        }
        _ => None,
    }
}

/// How long a bomb's explosion shows on the radar (nullspace
/// `CreateExplosion`).
const BLAST_TICKS: u64 = 125;
/// Bomb flash: 6 frames over 18 ticks.
const BOMB_FLASH_TICKS: u64 = 18;
/// The rocket's ignition sound (`rocket1`) lasts 32 751 samples at
/// 22 050 Hz (zubspace), then `rocket2` loops.
const ROCKET_IGNITION_TICKS: u64 = 149;

impl Effects {
    /// The camera shake now (pixels), see [`jitter_offset`].
    pub fn shake(&self, game: &Game) -> (f32, f32) {
        match self.jitter_start {
            Some(start) => jitter_offset(game.tick, start, game.world.arena.weapons.jitter_time),
            None => (0.0, 0.0),
        }
    }

    /// A weapon went off: bombs, mines and thors leave a dot on the radar.
    fn note_blast(&mut self, e: &sim::weapon::Explosion, tick: u64) {
        self.blasts.retain(|b| b.1 > tick);
        if e.kind.bomb().is_some() {
            let at = (e.x / 1000, e.y / 1000);
            self.blasts.push((at, tick + BLAST_TICKS));
        }
    }

    /// Where the radar shows an explosion at `tick`.
    pub fn blasts(&self, tick: u64) -> Vec<(i64, i64)> {
        let shown = self.blasts.iter().filter(|b| b.1 > tick);
        shown.map(|b| b.0).collect()
    }

    /// Handle the events of this frame's ticks: animations, sounds and
    /// messages for us.
    pub fn on_events(&mut self, game: &mut Game, sounds: &mut Sounds, chat: &mut Chat) {
        let me = game.me;
        let (mx, my) = (game.view_ship().x / 1000, game.view_ship().y / 1000);
        // Quieter with distance, silent past half a screen (nullspace).
        let radius = (crate::view::world_w().max(crate::view::world_h()) / 2.0).max(1.0);
        let volume = |x: i64, y: i64| {
            let (dx, dy) = ((x / 1000 - mx) as f32, (y / 1000 - my) as f32);
            1.0 - (dx * dx + dy * dy).sqrt() / radius
        };
        let tick = game.tick;
        for event in std::mem::take(&mut game.events) {
            match event {
                Event::Fired { player, kind } => {
                    let p = &game.world.players[player as usize];
                    let v = if player == me {
                        1.0
                    } else {
                        volume(p.ship.x, p.ship.y)
                    };
                    let emp = game.world.ships[p.kind.index()].weapons.emp_bomb;
                    if let Some(sfx) = fire_sound(&kind, emp) {
                        sounds.play_at(sfx, v);
                    }
                    let flash = match &kind {
                        WeaponKind::Thor(_) => true,
                        WeaponKind::Bomb(b) | WeaponKind::ProximityBomb(b) => !b.mine,
                        _ => false,
                    };
                    if player == me && flash {
                        self.bomb_flash = Some(tick);
                    }
                }
                Event::Explosion(e) => {
                    self.note_blast(&e, tick);
                    let (x, y) = ((e.x / 1000) as f32, (e.y / 1000) as f32);
                    let v = volume(e.x, e.y);
                    if let Some((effect, frames, ticks, sfx)) = explosion_look(&e.kind) {
                        self.add(effect, 0, frames, ticks, x, y, tick, true);
                        sounds.play_at(sfx, v);
                    }
                }
                Event::Damaged {
                    player, bomb: true, ..
                } if player == me => {
                    self.jitter_start = Some(tick);
                }
                Event::Killed { player, .. } => {
                    let p = &game.world.players[player as usize];
                    let v = if player == me {
                        1.0
                    } else {
                        volume(p.ship.x, p.ship.y)
                    };
                    sounds.play_at(Sfx::Explode1, v);
                }
                Event::Toggled { player, flag, on } if player == me => {
                    let sfx = match (flag, on) {
                        (flags::MULTIFIRE, true) => Sfx::MultiOn,
                        (flags::MULTIFIRE, false) => Sfx::MultiOff,
                        (_, false) => Sfx::Off,
                        (flags::STEALTH, true) => Sfx::Stealth,
                        (flags::CLOAK, true) => Sfx::Cloak,
                        (flags::XRADAR, true) => Sfx::XRadar,
                        _ => Sfx::Antiwarp,
                    };
                    sounds.play(sfx);
                }
                Event::Warped { player } if player == me => sounds.play(Sfx::Warp),
                Event::PortalPlaced { player } if player == me => sounds.play(Sfx::WarpPoint),
                Event::RocketStarted { player } if player == me => {
                    sounds.play(Sfx::Rocket1);
                    self.rocket_start = Some(tick);
                }
                Event::BricksDropped { player, count } if player == me && count > 0 => {
                    sounds.play(Sfx::Wall)
                }
                // The flag game (C nullspace: the flag sound when you take
                // a flag from the map; victory music for the winners when
                // `Misc:VictoryMusic` is on).
                Event::FlagTaken { player, .. } if player == me => sounds.play(Sfx::Flag),
                Event::FlagClaimed { .. } if flag_claim_sound(game, &event) => {
                    sounds.play(Sfx::Flag)
                }
                Event::FlagGameWon { frequency, points } => {
                    let mine = frequency == game.player().frequency;
                    if mine && game.world.arena.victory_music {
                        sounds.play(Sfx::Victory);
                    }
                    let who = if mine {
                        "Your team".to_owned()
                    } else {
                        format!("Team {frequency}")
                    };
                    chat.add(
                        Kind::Arena,
                        "",
                        &format!("{who} won the flag game! {points} points each."),
                    );
                }
                Event::FlagGameReset => {
                    chat.add(
                        Kind::Arena,
                        "",
                        "Nobody won the flag game in time: it starts again.",
                    );
                }
                Event::Notice { player, text } if player == me => {
                    chat.add(Kind::Notice, "", &text);
                }
                // Why F7 didn't attach (Continuum's messages).
                Event::AttachRefused { player, reason } if player == me => {
                    chat.add(Kind::Notice, "", reason.message());
                }
                Event::PrizeTaken {
                    player,
                    prize,
                    negative,
                    at_limit,
                } if player == me => {
                    sounds.play(Sfx::Prize);
                    let text = prize.message(negative);
                    if !text.is_empty() {
                        let limit = match (at_limit, negative) {
                            (true, false) => " MAX",
                            (true, true) => " MIN",
                            _ => "",
                        };
                        chat.add(Kind::Arena, "", &format!("{text}{limit}"));
                    }
                }
                _ => {}
            }
        }
        // The rocket's sustain loop runs after the ignition until it ends.
        let burns = rocket_burns(game);
        let rocket_on = burns
            && self
                .rocket_start
                .is_some_and(|t| tick >= t + ROCKET_IGNITION_TICKS);
        sounds.hold(Sfx::Rocket2, rocket_on);
        if !burns {
            self.rocket_start = None;
        }
        self.add_trails(game);
    }

    /// Engine exhaust and rocket flames for the ticks run this frame:
    /// while thrusting (or riding a rocket) a puff drops behind the ship
    /// every 8 ticks, drifts back and spreads into two (three for a
    /// rocket) as it fades.
    pub fn exhaust(&mut self, game: &Game, held: Input, ticks: u32) {
        let p = game.player();
        let s = game.ship();
        let alive = p.in_game && !p.is_dead();
        let rocket = s.rocket_ticks > 0;
        for _ in 0..ticks {
            self.puff_cooldown = self.puff_cooldown.saturating_sub(1);
            for puff in &mut self.puffs {
                puff.remaining = puff.remaining.saturating_sub(1);
                let elapsed = PUFF_DURATION - puff.remaining;
                if elapsed < PUFF_MOVE && puff.remaining % PUFF_TICKS_PER_FRAME == 0 {
                    puff.x += puff.vx * PUFF_TICKS_PER_FRAME as f32;
                    puff.y += puff.vy * PUFF_TICKS_PER_FRAME as f32;
                    puff.vx /= 2.0;
                    puff.vy /= 2.0;
                }
            }
            self.puffs.retain(|p| p.remaining > 0);
            if !alive || self.puff_cooldown > 0 {
                continue;
            }
            let forward = rocket || held.forward;
            let backward = !rocket && held.backward;
            if !forward && !backward {
                continue;
            }
            self.puff_cooldown = PUFF_COOLDOWN;
            let angle = (s.direction() as f32 * 9.0).to_radians();
            let (hx, hy) = (angle.sin(), -angle.cos());
            let r = (game.settings().radius_pixels() + 1) as f32;
            let (cx, cy) = ((s.x / 1000) as f32 - hx * r, (s.y / 1000) as f32 - hy * r);
            // Pushed back from the ship (forward for reverse thrust), at
            // 1.6 pixels per tick per frame step, plus the ship's speed.
            let sign = if backward && !forward { 1.0 } else { -1.0 };
            let (tx, ty) = (hx * 3.2 * sign, hy * 3.2 * sign);
            self.puffs.push(Puff {
                x: cx,
                y: cy,
                vx: tx + s.vx as f32 / 1000.0,
                vy: ty + s.vy as f32 / 1000.0,
                hx,
                hy,
                tx,
                ty,
                rocket: rocket && forward,
                remaining: PUFF_DURATION,
            });
        }
    }

    /// Draw exhaust and rocket puffs (under the ships).
    pub fn draw_exhaust(&self, art: &Art, tex: &[Texture2D], cam: (f32, f32)) {
        for p in &self.puffs {
            let elapsed = PUFF_DURATION - p.remaining;
            let moved = elapsed.min(PUFF_MOVE) as f32 / PUFF_MOVE as f32;
            let spread = 3.0 + moved * if p.rocket { 9.0 } else { 4.0 };
            // Sideways: perpendicular to the heading.
            let (sx, sy) = (-p.hy * spread, p.hx * spread);
            let (effect, frame) = if p.rocket {
                (Effect::Rocket, (elapsed / PUFF_TICKS_PER_FRAME).min(25))
            } else {
                (Effect::Exhaust, (elapsed / PUFF_TICKS_PER_FRAME).min(18))
            };
            let mut spots = vec![(p.x - sx, p.y - sy), (p.x + sx, p.y + sy)];
            if p.rocket {
                spots.push((p.x + p.tx * 0.75, p.y + p.ty * 0.75));
            }
            for (x, y) in spots {
                let (px, py) = to_screen(cam, x.trunc(), y.trunc());
                draw_effect(art, tex, effect, frame, px, py);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn add(
        &mut self,
        effect: Effect,
        first: u32,
        frames: u32,
        duration: u32,
        x: f32,
        y: f32,
        start: u64,
        over: bool,
    ) {
        self.anims.push(Anim {
            effect,
            first,
            frames,
            duration,
            x,
            y,
            start,
            over,
        });
    }

    /// Trails behind bullets (every 2 ticks) and bombs (every 5 ticks).
    fn add_trails(&mut self, game: &Game) {
        let (from, to) = (self.last_tick, game.tick);
        self.last_tick = to;
        let crossed = |n: u64| to / n > from / n;
        let (bullets, bombs) = (crossed(2), crossed(5));
        for w in &game.world.weapons.list {
            if !game.sees_weapon(w) {
                continue;
            }
            let (x, y) = ((w.x / 1000) as f32, (w.y / 1000) as f32);
            match &w.kind {
                WeaponKind::Bullet(b) | WeaponKind::BouncingBullet(b) if bullets => {
                    let start = (b.level as u32 + 3) * 14;
                    self.add(Effect::Gradient, start, 14, 14, x, y, to, false);
                }
                WeaponKind::Shrapnel { level, .. } if bullets => {
                    let start = (*level as u32 + 3) * 14;
                    self.add(Effect::Gradient, start, 14, 14, x, y, to, false);
                }
                WeaponKind::Burst { .. } if bullets => {
                    self.add(Effect::Gradient, 5 * 14, 14, 14, x, y, to, false);
                }
                WeaponKind::Bomb(b) | WeaponKind::ProximityBomb(b) if bombs && !b.mine => {
                    self.add(Effect::Trail, b.level as u32 * 10, 10, 30, x, y, to, false);
                }
                WeaponKind::Thor(_) if bombs => {
                    self.add(Effect::Trail, 40, 10, 30, x, y, to, false);
                }
                _ => {}
            }
        }
        self.anims.retain(|a| to < a.start + a.duration as u64);
    }

    /// Draw the animations under (`over` false) or over ships.
    pub fn draw(&self, game: &Game, art: &Art, tex: &[Texture2D], cam: (f32, f32), over: bool) {
        for a in self.anims.iter().filter(|a| a.over == over) {
            let elapsed = game.tick.saturating_sub(a.start) as u32;
            let per = (a.duration / a.frames).max(1);
            let frame = a.first + (elapsed / per).min(a.frames - 1);
            let (sx, sy) = to_screen(cam, a.x, a.y);
            if a.effect == Effect::Gradient {
                // Trails are single pixels of the gradient's colours.
                let c = art
                    .effect(Effect::Gradient)
                    .image
                    .get(frame % 14, frame / 14);
                draw_rectangle(sx, sy, 1.0, 1.0, Color::from_rgba(c[0], c[1], c[2], c[3]));
            } else {
                draw_effect(art, tex, a.effect, frame, sx, sy);
            }
        }
        // Our bomb flash, in front of the ship.
        if over {
            if let Some(t) = self.bomb_flash {
                let elapsed = game.tick.saturating_sub(t);
                if elapsed < BOMB_FLASH_TICKS && !game.player().is_dead() {
                    let s = game.ship();
                    let r = game.settings().radius_pixels() + 3;
                    let (dx, dy) = sim::trig::scaled(s.direction(), r);
                    let (sx, sy) =
                        to_screen(cam, (s.x / 1000 + dx) as f32, (s.y / 1000 + dy) as f32);
                    draw_effect(art, tex, Effect::BombFlash, (elapsed / 3) as u32, sx, sy);
                }
            }
        }
    }
}

/// The sound of firing a weapon (plushmonkey's nullspace `GetAudioType`).
fn fire_sound(kind: &WeaponKind, emp: bool) -> Option<Sfx> {
    const GUNS: [Sfx; 4] = [Sfx::Gun1, Sfx::Gun2, Sfx::Gun3, Sfx::Gun4];
    const BOMBS: [Sfx; 4] = [Sfx::Bomb1, Sfx::Bomb2, Sfx::Bomb3, Sfx::Bomb4];
    const EBOMBS: [Sfx; 4] = [Sfx::Ebomb1, Sfx::Ebomb2, Sfx::Ebomb3, Sfx::Ebomb4];
    const MINES: [Sfx; 4] = [Sfx::Mine1, Sfx::Mine2, Sfx::Mine3, Sfx::Mine4];
    let pick = |set: [Sfx; 4], level: u8| set[(level as usize).min(3)];
    Some(match kind {
        WeaponKind::Bullet(b) | WeaponKind::BouncingBullet(b) => pick(GUNS, b.level),
        WeaponKind::Bomb(b) | WeaponKind::ProximityBomb(b) => {
            if emp {
                pick(EBOMBS, b.level)
            } else if b.mine {
                pick(MINES, b.level)
            } else {
                pick(BOMBS, b.level)
            }
        }
        WeaponKind::Repel => Sfx::Repel,
        WeaponKind::Decoy { .. } => Sfx::Decoy,
        WeaponKind::Burst { .. } => Sfx::Burst,
        WeaponKind::Thor(_) => Sfx::Thor,
        WeaponKind::Shrapnel { .. } => return None,
    })
}

/// Bricks: enemy bricks row 0, our team's row 1, animated.
pub fn draw_bricks(game: &Game, art: &Art, tex: &[Texture2D], cam: (f32, f32)) {
    let sheet = art.effect(Effect::Brick);
    let freq = game.player().frequency;
    for b in &game.map().bricks {
        let frame = animation_frame(game.tick, 10, 100) + if b.frequency == freq { 10 } else { 0 };
        let (sx, sy) = to_screen(cam, (b.x * 16) as f32, (b.y * 16) as f32);
        draw_sub(&tex[eidx(Effect::Brick)], sx, sy, sheet.frame_rect(frame));
    }
    // Our portal.
    if let Some((x, y)) = game.ship().portal {
        let (sx, sy) = to_screen(cam, (x / 1000) as f32, (y / 1000) as f32);
        let frame = animation_frame(game.tick, 10, 100);
        draw_effect(art, tex, Effect::WarpPoint, frame, sx, sy);
    }
}

/// Greens on the map (animated; death greens where the ship died).
pub fn draw_greens(
    game: &Game,
    art: &Art,
    tex: &[Texture2D],
    cam: (f32, f32),
    sniper_bonus: Option<&Texture2D>,
) {
    let sheet = art.effect(Effect::Prizes);
    let frame = animation_frame(game.tick, 10, 100);
    for g in &game.world.greens.list {
        let (sx, sy) = to_screen(cam, (g.px / 1000) as f32, (g.py / 1000) as f32);
        if let Some(bonus) = sniper_bonus.filter(|_| game.world.arena.sniper_1996) {
            // Original executable 0x412b20: (age_ticks / 12) % 10.
            let frame = (g.age_ticks / 12) % 10;
            draw_sub(bonus, sx, sy, (frame * 16, 0, 16, 16));
        } else {
            draw_sub(&tex[eidx(Effect::Prizes)], sx, sy, sheet.frame_rect(frame));
        }
    }
}

/// `colors.bm2` rows, each cycling with the tick (nullspace `Colors.h`).
const RADAR_PRIZE: u32 = 23;
const RADAR_PORTAL: u32 = 25;
const RADAR_TEAM_FLAG: u32 = 26;
const RADAR_ENEMY_FLAG: u32 = 31;
/// With a King of the Hill crown.
const RADAR_ENEMY_CROWN: u32 = 32;
const RADAR_ENEMY_TARGET: u32 = 33;
const RADAR_ENEMY: u32 = 34;
const RADAR_BOMB: u32 = 35;
const RADAR_TEAM_DECOY: u32 = 36;
const RADAR_EXPLOSION: u32 = 37;

/// A dot on the radar: where (world pixels), its colour, and how many
/// pixels wide and high.
pub type Mark = ((i64, i64), Color, f32);

/// A ship with flags has a bigger dot (nullspace `Radar::GetIndicator`).
pub fn dot_size(flags: u16) -> f32 {
    if flags > 0 {
        3.0
    } else {
        2.0
    }
}

/// The colour row of an enemy's dot (nullspace `Radar::GetIndicator`): red
/// with flags where `Flag:FlaggerOnRadar` is on, else a lighter blue from
/// bounty `target` (`?target`) up.
fn enemy_row(game: &Game, enemy: &sim::player::Player, target: u32) -> u32 {
    if enemy.ship.flags > 0 && game.world.arena.flags.flagger_on_radar {
        RADAR_ENEMY_FLAG
    } else if game.mode.has_crown(enemy.id) {
        RADAR_ENEMY_CROWN
    } else if u32::from(enemy.ship.bounty) >= target {
        RADAR_ENEMY_TARGET
    } else {
        RADAR_ENEMY
    }
}

/// Other ships the radar shows: (player id, pixel position, same team).
/// As zero (MIT) and Continuum: stealthed enemies only show with X-radar;
/// cloak hides a ship from eyes, not from radar. Riders have no dot of their
/// own; a stealthed carrier shows if one of its riders isn't stealthed
/// (nullspace `Radar::RenderPlayer`).
pub fn ship_marks(game: &Game) -> Vec<(u16, (i64, i64), bool)> {
    let me = game.player();
    let xradar = me.ship.status & sim::ship::flags::XRADAR != 0;
    game.world
        .players
        .iter()
        .filter(|p| p.id != me.id && p.in_game && !p.left && !p.is_dead())
        .filter(|p| p.attached_to.is_none())
        .filter_map(|p| {
            let team = p.frequency == me.frequency;
            let stealthed =
                |p: &sim::player::Player| p.ship.status & sim::ship::flags::STEALTH != 0;
            let hidden = !team
                && !xradar
                && stealthed(p)
                && (game.world.turrets_of(p.id).iter())
                    .all(|&t| stealthed(&game.world.players[t as usize]));
            (!hidden).then_some((p.id, (p.ship.x / 1000, p.ship.y / 1000), team))
        })
        .collect()
}

/// Whether another player's ship is drawn on screen: alive, and not a
/// cloaked enemy (X-radar shows cloaked ships).
pub fn ship_drawn(game: &Game, id: u16) -> bool {
    let me = game.player();
    let Some(p) = game.world.players.get(id as usize) else {
        return false;
    };
    let team = p.frequency == me.frequency;
    let xradar = me.ship.status & sim::ship::flags::XRADAR != 0;
    p.id != me.id
        && p.in_game
        && !p.left
        && !p.is_dead()
        && (team || p.ship.status & sim::ship::flags::CLOAK == 0 || xradar)
}

/// Everything on the radar but our own ship: greens, bombs and mines we may
/// see, decoys, our team's flags, other ships, our portal, and `blasts`
/// ([`Effects::blasts`]). `target`: the bounty from which an enemy stands
/// out (`?target`).
pub fn radar_marks(game: &Game, art: &Art, target: u32, blasts: &[(i64, i64)]) -> Vec<Mark> {
    let colours = &art.effect(Effect::Colors).image;
    let width = colours.width.max(1) as u64;
    let row = |row| {
        let c = colours.get((game.tick % width) as u32, row);
        Color::from_rgba(c[0], c[1], c[2], 255)
    };
    let colour = row(RADAR_PRIZE);
    let mut marks: Vec<Mark> = game
        .world
        .greens
        .list
        .iter()
        .map(|g| ((g.px / 1000 + 8, g.py / 1000 + 8), colour, 2.0))
        .collect();
    // Weapons the ship's settings let it see (bombs and mines flash grey),
    // and decoys: our team's brown, so that we know them
    // (nullspace `Radar::RenderDecoy`).
    let me = game.player();
    let sees = &game.world.ships[me.kind.index()].weapons;
    for w in &game.world.weapons.list {
        if !game.sees_weapon(w) {
            continue;
        }
        let colour = match w.radar_dot(me.frequency, sees.see_bomb_level, sees.see_mines) {
            Some(RadarDot::Bomb) => row(RADAR_BOMB),
            Some(RadarDot::Decoy { team: true }) => row(RADAR_TEAM_DECOY),
            Some(RadarDot::Decoy { team: false }) => row(RADAR_ENEMY),
            None => continue,
        };
        let mut mark = ((w.x / 1000, w.y / 1000), colour, 2.0);
        // An enemy's decoy looks just like his ship.
        if let WeaponKind::Decoy { .. } = w.kind {
            let owner = game.world.players.get(w.owner as usize);
            if let Some(p) = owner.filter(|_| w.frequency != me.frequency) {
                mark.1 = row(enemy_row(game, p, target));
                mark.2 = dot_size(p.ship.flags);
            }
        }
        marks.push(mark);
    }
    // Your team's flags on the map, flashing red and orange (C nullspace:
    // only those).
    for f in &game.world.flag_game.flags {
        if let sim::flaggame::FlagState::OnMap { x, y, owner } = *f {
            if owner == Some(me.frequency) && me.flagging_delay == 0 {
                let at = (x * 16 + 8, y * 16 + 8);
                marks.push((at, row(RADAR_TEAM_FLAG), 2.0));
            }
        }
    }
    // Other ships: your team yellow, enemies by flags and bounty.
    for (id, at, team) in ship_marks(game) {
        let p = &game.world.players[id as usize];
        let c = if team {
            Color::from_rgba(255, 255, 57, 255)
        } else {
            row(enemy_row(game, p, target))
        };
        marks.push((at, c, dot_size(p.ship.flags)));
    }
    // Bombs that went off, flashing red.
    let blast = row(RADAR_EXPLOSION);
    marks.extend(blasts.iter().map(|&at| (at, blast, 2.0)));
    // Your portal, a small white dot going round.
    if let Some((x, y)) = me.ship.portal {
        let (dx, dy) = portal_spin(me.ship.portal_ticks);
        let at = (x / 1000 - 8 + dx * 16, y / 1000 - 8 + dy * 16);
        marks.push((at, row(RADAR_PORTAL), 1.0));
    }
    marks
}

/// Which corner of its square tile (0 or 1 tiles right and down) the
/// portal's dot is in with `ticks` left: one and a half rounds a second
/// (nullspace `ShipController::Render`).
fn portal_spin(ticks: u32) -> (i64, i64) {
    match ticks * 3 % 200 / 50 {
        0 => (0, 1),
        1 => (1, 1),
        2 => (1, 0),
        _ => (0, 0),
    }
}

/// Weapons in flight (decoys are drawn as their owner's ship).
pub fn draw_weapons(
    game: &Game,
    art: &Art,
    tex: &[Texture2D],
    ships: &Texture2D,
    nightwasp: &Texture2D,
    cam: (f32, f32),
) {
    let t = game.tick;
    for w in &game.world.weapons.list {
        if !game.sees_weapon(w) {
            continue;
        }
        let (sx, sy) = to_screen(cam, (w.x / 1000) as f32, (w.y / 1000) as f32);
        if let Some((effect, frame)) = weapon_picture(w, t) {
            draw_effect(art, tex, effect, frame, sx, sy);
            continue;
        }
        if let WeaponKind::Decoy { rotation } = &w.kind {
            let owner = &game.world.players[w.owner as usize];
            let r = *rotation as u32;
            // Mirrors the owner's turning.
            let dir = ((r + 40) - (((owner.ship.direction() + 40) - r) % 40)) % 40;
            let size = art.ship_frame();
            let (sheet, index) = if owner.kind == ShipKind::Nightwasp {
                (nightwasp, 0)
            } else {
                (ships, owner.kind.index() as u32)
            };
            let half = size as f32 / 2.0;
            draw_sub(
                sheet,
                (sx - half).round(),
                (sy - half).round(),
                crate::art::ship_rect(size, index, dir),
            );
        }
    }
}

/// The picture and frame a weapon shows at tick `t` (decoys are drawn as
/// their owner's ship instead: `None`).
pub fn weapon_picture(w: &sim::weapon::Weapon, t: u64) -> Option<(Effect, u32)> {
    {
        Some(match &w.kind {
            WeaponKind::Bullet(b) => (
                Effect::Bullets,
                b.level as u32 * 4 + animation_frame(t, 4, 20),
            ),
            WeaponKind::BouncingBullet(b) => (
                Effect::Bullets,
                b.level as u32 * 4 + 20 + animation_frame(t, 4, 20),
            ),
            WeaponKind::Bomb(b) | WeaponKind::ProximityBomb(b) => {
                let a = animation_frame(t, 10, 100);
                let level = b.level as u32 * 10;
                if b.mine {
                    (Effect::Mines, level + if b.emp { 40 } else { 0 } + a)
                } else if b.emp {
                    (Effect::Bombs, level + 40 + a)
                } else if b.remaining_bounces > 0 {
                    (Effect::Bombs, level + 80 + a)
                } else {
                    (Effect::Bombs, level + a)
                }
            }
            WeaponKind::Thor(_) => (Effect::Bombs, 120 + animation_frame(t, 10, 100)),
            WeaponKind::Shrapnel { level, bouncing } => (
                Effect::Shrapnel,
                *level as u32 * 10 + *bouncing as u32 * 30 + animation_frame(t, 10, 60),
            ),
            WeaponKind::Repel => (Effect::Repel, (w.age / 6) % 10),
            WeaponKind::Burst { active } => (
                Effect::Bullets,
                16 + *active as u32 * 20 + animation_frame(t, 4, 20),
            ),
            WeaponKind::Decoy { .. } => return None,
        })
    }
}

/// Where light comes from this frame (Settings > Video > Light effects):
/// each weapon in flight, exhaust and rocket puffs, and explosions, with
/// the picture frame they show (for its colour), the world pixel and how
/// strong (fading effects grow weaker).
pub fn light_sources(game: &Game, effects: &Effects) -> Vec<(Effect, u32, f32, f32, f32)> {
    let t = game.tick;
    let mut out: Vec<(Effect, u32, f32, f32, f32)> = game
        .world
        .weapons
        .list
        .iter()
        .filter_map(|w| {
            let (e, f) = weapon_picture(w, t)?;
            Some((e, f, (w.x / 1000) as f32, (w.y / 1000) as f32, 1.0))
        })
        .collect();
    for p in &effects.puffs {
        let elapsed = PUFF_DURATION - p.remaining;
        let (e, f) = if p.rocket {
            (Effect::Rocket, (elapsed / PUFF_TICKS_PER_FRAME).min(25))
        } else {
            (Effect::Exhaust, (elapsed / PUFF_TICKS_PER_FRAME).min(18))
        };
        let power = p.remaining as f32 / PUFF_DURATION as f32;
        out.push((e, f, p.x, p.y, power * 0.6));
    }
    for a in &effects.anims {
        if matches!(a.effect, Effect::Gradient | Effect::Trail) {
            continue;
        }
        let elapsed = t.saturating_sub(a.start) as u32;
        if elapsed >= a.duration {
            continue;
        }
        let per = (a.duration / a.frames).max(1);
        let frame = a.first + (elapsed / per).min(a.frames - 1);
        let power = 1.0 - elapsed as f32 / a.duration as f32;
        out.push((a.effect, frame, a.x, a.y, power));
    }
    out
}

/// The indicators down the screen edges (nullspace-rs `render_icons`):
/// on the right, gun and bomb level and the four toggles; on the left,
/// burst, repel, decoy, thor, brick, rocket and portal with their counts.
/// Something you don't have shows as a small stub at the edge.
/// `left`: where the left-hand item column starts (0 normally; the ship
/// settings editor's panel edge, owner 2026-12-08).
pub fn draw_indicators(game: &Game, art: &Art, tex: &[Texture2D], font: &Font, left: f32) {
    let icons = art.effect(Effect::Icons);
    let (iw, ih) = icons.frame_size();
    let (iw, ih) = (iw as f32, ih as f32);
    let y = (crate::view::ui_h() / 2.0).floor() - 52.0;
    let right = crate::view::ui_w() - iw;
    let s = game.ship();
    let icon = |index: u32, x: f32, y: f32| {
        draw_sub(&tex[eidx(Effect::Icons)], x, y, icons.frame_rect(index));
    };
    let stub = iw - 4.0;

    // Guns: level + multifire (on 3, available 6) + bouncing (+9).
    match gun_icon(s) {
        Some(i) => icon(i, right, y),
        None => icon(0, right + stub, y),
    }
    match bomb_icon(s) {
        Some(i) => icon(i, right, y + ih),
        None => icon(18, right + stub, y + ih),
    }
    for (row, (flag, on_index)) in [
        (flags::STEALTH, 32),
        (flags::CLOAK, 34),
        (flags::XRADAR, 36),
        (flags::ANTIWARP, 38),
    ]
    .into_iter()
    .enumerate()
    {
        let yy = y + ih * (row as f32 + 2.0);
        if s.status & flag != 0 {
            icon(on_index, right, yy);
        } else if s.capability & flag != 0 {
            icon(on_index + 1, right, yy);
        } else {
            icon(on_index + 1, right + stub, yy);
        }
    }

    let digits = art.effect(Effect::IconFont);
    for (row, (index, count)) in [
        (30, s.bursts),
        (31, s.repels),
        (40, s.decoys),
        (41, s.thors),
        (42, s.bricks),
        (43, s.rockets),
        (46, s.portals),
    ]
    .into_iter()
    .enumerate()
    {
        let yy = y + ih * row as f32;
        if count == 0 {
            icon(index, left - stub, yy);
        } else {
            icon(index, left, yy);
            if count > 1 {
                draw_sub(
                    &tex[eidx(Effect::IconFont)],
                    left + iw - 3.0,
                    yy + 6.0,
                    digits.frame_rect((count as u32).min(10)),
                );
            }
        }
    }

    // Timers under the right-hand icons: portal, shields, super.
    let mut ty = y + ih * 7.0;
    let mut timer = |effect: Effect, label: String| {
        let frame = animation_frame(game.tick, 10, 100);
        let sheet = art.effect(effect);
        let (fw, fh) = sheet.frame_size();
        let x = crate::view::ui_w() - fw as f32;
        draw_sub(&tex[eidx(effect)], x, ty, sheet.frame_rect(frame));
        text(font, &label, x - 44.0, ty + fh as f32 - 4.0, 14, YELLOW);
        ty += fh as f32 + 2.0;
    };
    if s.portal.is_some() {
        timer(
            Effect::WarpPoint,
            format!("{:.1}", s.portal_ticks as f32 / 100.0),
        );
    }
    if s.shield_ticks > 0 {
        let total = game.settings().weapons.shield_time.max(1);
        timer(Effect::Shield, format!("{}%", s.shield_ticks * 100 / total));
    }
    if s.super_ticks > 0 {
        timer(
            Effect::Super,
            format!("{:.1}", s.super_ticks as f32 / 100.0),
        );
    }
}

fn gun_icon(s: &sim::ship::Ship) -> Option<u32> {
    if s.guns == 0 {
        return None;
    }
    let mut i = 0;
    if s.capability & flags::MULTIFIRE != 0 {
        i = if s.multifire { 3 } else { 6 };
    }
    if s.capability & flags::BOUNCING_BULLETS != 0 {
        i += 9;
    }
    Some(i + s.guns as u32 - 1)
}

fn bomb_icon(s: &sim::ship::Ship) -> Option<u32> {
    if s.bombs == 0 {
        return None;
    }
    let prox = s.capability & flags::PROXIMITY != 0;
    let shrap = s.shrapnel > 0;
    let i = 18
        + match (prox, shrap) {
            (true, false) => 3,
            (true, true) => 9,
            (false, true) => 6,
            (false, false) => 0,
        };
    Some(i + s.bombs as u32 - 1)
}

/// Whether a turf flag claim sounds for us: the flag sound plays when the
/// player we see the game as (ourselves, or the one we're spectating)
/// claims a turf flag, as in C nullspace's `Game::OnFlagClaim` (owner,
/// 2026-12-09: replicate it).
fn flag_claim_sound(game: &Game, e: &sim::world::Event) -> bool {
    let sim::world::Event::FlagClaimed { player, .. } = *e else {
        return false;
    };
    let viewer = if game.spectating() {
        game.watched.unwrap_or(game.me)
    } else {
        game.me
    };
    player == viewer
}

/// Whether our rocket is burning. The timer of a wreck, or of a ship left to
/// watch, stands still: it doesn't count (owner, 2026-12-30: the sound went
/// on until the next ship).
fn rocket_burns(game: &Game) -> bool {
    let p = game.player();
    p.in_game && !p.is_dead() && !p.spectating && p.ship.rocket_ticks > 0
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_rocket_ends_with_its_ship() {
        let mut g = crate::game::Game::new(sim::map::TileMap::empty());
        let me = g.me as usize;
        let burning = |g: &mut crate::game::Game| {
            let p = &mut g.world.players[me];
            p.in_game = true;
            p.enter_delay = 0;
            p.ship.rocket_ticks = 500;
        };
        burning(&mut g);
        assert!(super::rocket_burns(&g));
        // Killed.
        g.world.players[me].enter_delay = 300;
        assert!(!super::rocket_burns(&g));
        // Watching, as after the last life of a Team versus match.
        burning(&mut g);
        g.toggle_spectate();
        assert!(g.ship().rocket_ticks > 0 && !super::rocket_burns(&g));
    }

    #[test]
    fn claiming_a_turf_flag_plays_the_flag_sound() {
        use sim::world::Event;
        let mut g = crate::game::Game::new(sim::map::TileMap::empty());
        let other = g.world.add_player(sim::settings::ShipKind::Warbird, 1);
        let me = g.me;
        let claim = |player| Event::FlagClaimed {
            flag: 0,
            player,
            team: 0,
        };
        assert!(super::flag_claim_sound(&g, &claim(me)));
        assert!(!super::flag_claim_sound(&g, &claim(other)));
        // Spectating: the player you watch (C nullspace's spectated player).
        g.toggle_spectate();
        g.watched = Some(other);
        assert!(super::flag_claim_sound(&g, &claim(other)));
        assert!(!super::flag_claim_sound(&g, &claim(me)));
    }

    #[test]
    fn enemies_with_flags_are_red_on_the_radar() {
        use sim::settings::ShipKind;
        let art = crate::art::Art::load(&[]);
        let mut g = crate::game::Game::new(sim::map::TileMap::empty());
        let mate = g.world.add_player(ShipKind::Warbird, 0);
        let enemy = g.world.add_player(ShipKind::Javelin, 1);
        let rider = g.world.add_player(ShipKind::Javelin, 1);
        g.run_tick(sim::ship::Input::NONE);
        g.world.greens.list.clear();
        for (k, id) in [mate, enemy, rider].into_iter().enumerate() {
            let p = &mut g.world.players[id as usize];
            p.ship.x = (100 + k as i64) * 16_000;
            p.ship.flags = 1;
        }
        // (tile, red, size) of each dot.
        let dots = |g: &crate::game::Game| -> Vec<(i64, bool, f32)> {
            let marks = super::radar_marks(g, &art, 20, &[]);
            let red = |c: macroquad::prelude::Color| c.r > 0.9 && c.g < 0.5;
            marks.iter().map(|m| (m.0 .0 / 16, red(m.1), m.2)).collect()
        };
        g.world.arena.flags.flagger_on_radar = true;
        let all = [(100, false, 3.0), (101, true, 3.0), (102, true, 3.0)];
        assert_eq!(dots(&g), all, "only enemies turn red");
        g.world.players[enemy as usize].ship.flags = 0;
        assert_eq!(dots(&g)[1], (101, false, 2.0));
        g.world.players[enemy as usize].ship.flags = 1;
        g.world.arena.flags.flagger_on_radar = false;
        assert_eq!(dots(&g)[1], (101, false, 3.0), "the setting is off");
        g.world.arena.flags.flagger_on_radar = true;

        // A rider has no dot; unstealthed, he gives his carrier away.
        g.world.players[rider as usize].attached_to = Some(enemy);
        let stealth = sim::ship::flags::STEALTH;
        g.world.players[enemy as usize].ship.status |= stealth;
        assert_eq!(dots(&g), all[..2]);
        g.world.players[rider as usize].ship.status |= stealth;
        assert_eq!(dots(&g), all[..1]);
    }

    #[test]
    fn bombs_explosions_and_the_portal_on_the_radar() {
        let art = crate::art::Art::load(&[]);
        let mut g = crate::game::Game::new(sim::map::TileMap::empty());
        g.world.greens.list.clear();
        // A bomb seen: grey, on and off.
        g.world.ships[0].weapons.see_bomb_level = 1;
        let (s, arena, me) = (g.world.ships[0], g.world.arena, g.me);
        let bomb = WeaponKind::Bomb(BombWeapon::new(0, false, false, 0));
        let at = 8_000_000;
        let w = &mut g.world.weapons;
        w.spawn(me, 0, &s, &arena, at, at, 0, 0, 0, bomb);
        // How a dot of the first kind on the radar changes in one round.
        let flashes = |g: &mut crate::game::Game, blasts: &[(i64, i64)]| {
            let mut seen: Vec<[u8; 4]> = Vec::new();
            for t in 0..128 {
                g.tick = t;
                let c = super::radar_marks(g, &art, 20, blasts)[0].1.into();
                if seen.last() != Some(&c) {
                    seen.push(c);
                }
            }
            (seen[0], seen[1], seen.len())
        };
        const OFF: [u8; 4] = [0, 0, 0, 255];
        assert_eq!(flashes(&mut g, &[]), ([173, 173, 173, 255], OFF, 16));
        g.world.weapons.list.clear();
        assert_eq!(flashes(&mut g, &[(5, 5)]), ([206, 8, 8, 255], OFF, 16));

        // An explosion stays for 1.25 s; a bullet's shows nothing.
        let mut e = Effects::default();
        let boom = |kind| sim::weapon::Explosion {
            kind,
            x: 7_000,
            y: 9_000,
            owner: 0,
            frequency: 0,
            hit_player: None,
            remaining_ticks: 0,
            harmless: false,
            fired_tick: 0,
        };
        let bullet = WeaponKind::Bullet(BulletWeapon {
            level: 0,
            multi: false,
            link: None,
        });
        e.note_blast(&boom(bullet), 100);
        assert!(e.blasts(100).is_empty());
        e.note_blast(&boom(bomb), 100);
        assert_eq!(e.blasts(224), [(7, 9)]);
        assert!(e.blasts(225).is_empty());

        // The portal: one white pixel, round and round.
        let p = g.player_mut();
        p.ship.portal = Some((8_008_000, 8_008_000));
        let mut spots = Vec::new();
        for ticks in (0..200).rev() {
            g.player_mut().ship.portal_ticks = ticks;
            let m = super::radar_marks(&g, &art, 20, &[])[0];
            assert_eq!((<[u8; 4]>::from(m.1), m.2), ([255; 4], 1.0));
            if spots.last() != Some(&m.0) {
                spots.push(m.0);
            }
        }
        let round = [(8000, 8000), (8016, 8000), (8016, 8016), (8000, 8016)];
        assert_eq!(spots[..4], round);
        assert_eq!(spots.len(), 12, "three rounds in two seconds");
    }

    #[test]
    fn only_our_team_can_tell_a_decoy_from_a_ship() {
        use sim::settings::ShipKind;
        let art = crate::art::Art::load(&[]);
        let mut g = crate::game::Game::new(sim::map::TileMap::empty());
        let mate = g.world.add_player(ShipKind::Warbird, 0);
        let enemy = g.world.add_player(ShipKind::Warbird, 1);
        g.run_tick(sim::ship::Input::NONE);
        g.world.greens.list.clear();
        for id in [g.me, mate, enemy] {
            let (s, p) = (g.world.ships[0], g.world.players[id as usize]);
            let decoy = WeaponKind::Decoy { rotation: 0 };
            let (x, y) = (p.ship.x, p.ship.y);
            let w = &mut g.world.weapons;
            w.spawn(id, p.frequency, &s, &g.world.arena, x, y, 0, 0, 0, decoy);
        }
        let marks = super::radar_marks(&g, &art, 20, &[]);
        let colours: Vec<[u8; 4]> = marks.iter().map(|m| m.1.into()).collect();
        const BROWN: [u8; 4] = [173, 115, 16, 255];
        const YELLOW: [u8; 4] = [255, 255, 57, 255];
        // Decoys first (mine, a teammate's, an enemy's), then the ships.
        assert_eq!(colours[..2], [BROWN, BROWN]);
        assert_eq!(colours[3], YELLOW);
        assert_eq!(colours[2], colours[4], "an enemy's looks like his ship");
        assert_eq!(colours.len(), 5);
    }

    #[test]
    fn our_teams_flags_flash_red_and_orange() {
        use sim::flaggame::FlagState;
        let art = crate::art::Art::load(&[]);
        let mut g = crate::game::Game::new(sim::map::TileMap::empty());
        g.world.greens.list.clear();
        g.player_mut().flagging_delay = 0;
        let flag = |x, owner| FlagState::OnMap { x, y: 5, owner };
        g.world
            .set_flags(vec![flag(1, Some(0)), flag(2, Some(1)), flag(3, None)]);
        let mut seen = Vec::new();
        for t in 0..128 {
            g.tick = t;
            let marks = super::radar_marks(&g, &art, 20, &[]);
            assert_eq!(marks.len(), 1, "only our own");
            let c = <[u8; 4]>::from(marks[0].1);
            if seen.last() != Some(&c) {
                seen.push(c);
            }
        }
        const RED: [u8; 4] = [206, 8, 8, 255];
        const ORANGE: [u8; 4] = [255, 165, 66, 255];
        assert_eq!(seen[..4], [RED, ORANGE, RED, ORANGE]);
        assert_eq!(seen.len(), 9, "about seven colours a second");
    }

    #[test]
    fn enemies_worth_the_target_bounty_are_a_lighter_blue() {
        use sim::settings::ShipKind;
        let art = crate::art::Art::load(&[]);
        let mut g = crate::game::Game::new(sim::map::TileMap::empty());
        let mate = g.world.add_player(ShipKind::Warbird, 0);
        let enemy = g.world.add_player(ShipKind::Javelin, 1);
        g.run_tick(sim::ship::Input::NONE);
        g.world.greens.list.clear();
        g.world.arena.flags.flagger_on_radar = true;
        let colours = |g: &crate::game::Game, target| -> Vec<[u8; 3]> {
            let marks = super::radar_marks(g, &art, target, &[]);
            let rgb = |c: macroquad::prelude::Color| <[u8; 4]>::from(c);
            (marks.iter().map(|m| rgb(m.1)))
                .map(|c| [c[0], c[1], c[2]])
                .collect()
        };
        const YELLOW: [u8; 3] = [255, 255, 57];
        const BLUE: [u8; 3] = [82, 82, 214];
        const LIGHT: [u8; 3] = [165, 165, 255];
        g.world.players[mate as usize].ship.bounty = 500;
        for (bounty, target, colour) in [(19, 20, BLUE), (20, 20, LIGHT), (20, 50, BLUE)] {
            g.world.players[enemy as usize].ship.bounty = bounty;
            assert_eq!(colours(&g, target), [YELLOW, colour], "{bounty} {target}");
        }
        // A crown counts for more (Continuum), in purple; not a teammate's.
        g.set_crowns(true);
        let id = enemy;
        g.mode.show_king(
            g.me,
            Some(&modes::king::Show {
                playing: true,
                crowns: vec![mate, id],
                ..Default::default()
            }),
        );
        assert_eq!(colours(&g, 20), [YELLOW, [173, 107, 247]]);
        // Flags count for more.
        g.world.players[enemy as usize].ship.bounty = 90;
        g.world.players[enemy as usize].ship.flags = 1;
        assert_eq!(colours(&g, 20)[1], [255, 57, 74]);
    }

    #[test]
    fn cloaked_enemy_drawn_only_with_xradar() {
        use sim::ship::flags;
        let mut g = crate::game::Game::new(sim::map::TileMap::empty());
        let mate = g.world.add_player(sim::settings::ShipKind::Warbird, 0);
        let foe = g.world.add_player(sim::settings::ShipKind::Warbird, 1);
        g.run_tick(sim::ship::Input::NONE);
        g.world.players[mate as usize].ship.status |= flags::CLOAK;
        g.world.players[foe as usize].ship.status |= flags::CLOAK;
        assert!(
            super::ship_drawn(&g, mate),
            "your team's cloaked ships still show"
        );
        assert!(!super::ship_drawn(&g, foe));
        g.player_mut().ship.status |= flags::XRADAR;
        assert!(super::ship_drawn(&g, foe));
    }

    #[test]
    fn other_ships_on_radar() {
        use sim::ship::flags;
        let mut g = crate::game::Game::new(sim::map::TileMap::empty());
        let mate = g.world.add_player(sim::settings::ShipKind::Warbird, 0);
        let foe = g.world.add_player(sim::settings::ShipKind::Warbird, 1);
        let sneak = g.world.add_player(sim::settings::ShipKind::Warbird, 1);
        g.run_tick(sim::ship::Input::NONE);
        g.world.players[sneak as usize].ship.status |= flags::STEALTH;
        // Cloak hides from eyes, not from radar (zero, as Continuum).
        g.world.players[foe as usize].ship.status |= flags::CLOAK;
        let marks = super::ship_marks(&g);
        let ids: Vec<(u16, bool)> = marks.iter().map(|m| (m.0, m.2)).collect();
        assert_eq!(ids, [(mate, true), (foe, false)]);
        g.player_mut().ship.status |= flags::XRADAR;
        assert_eq!(super::ship_marks(&g).len(), 3);
    }

    use super::*;
    use sim::weapon::{BombWeapon, BulletWeapon};

    /// A Trench Wars Shark mine (an EMP bomb there) pushed into a wall by
    /// an enemy repel goes off with the purple EMP burst on screen.
    #[test]
    fn repelled_emp_mine_bursts_on_the_wall() {
        use sim::settings::{ArenaSettings, ShipKind, ShipSettings};
        let cfg = sim::cfg::Cfg::parse(include_str!("../../../assets/ships/trench.conf"));
        let mut map = sim::map::TileMap::empty();
        for y in 490..530 {
            map.set(530, y, 1);
        }
        let mut g = crate::game::Game::new(map);
        g.world.arena = ArenaSettings::from_cfg(&cfg);
        g.world.ships =
            ShipKind::ALL.map(|k| ShipSettings::from_cfg(&cfg, k).unwrap_or(ShipSettings::svs(k)));
        let me = g.me;
        g.world.players[me as usize].kind = ShipKind::Shark;
        let shark = g.world.add_player(ShipKind::Shark, 1);
        g.run_tick(sim::ship::Input::NONE);
        let c = 512 * 16000 + 8000;
        for (id, x) in [(me, c), (shark, c + 6 * 16000)] {
            let s = &mut g.world.players[id as usize].ship;
            (s.x, s.y, s.vx, s.vy) = (x, c, 0, 0);
            s.energy = s.max_energy;
            s.repels = 3;
        }
        let mut lay = vec![sim::ship::Input::NONE; 2];
        lay[shark as usize].mine = true;
        g.world.step(&lay);
        g.world.players[shark as usize].ship.y = c - 200 * 16000;
        assert!(g
            .world
            .weapons
            .list
            .iter()
            .any(|w| w.kind.bomb().is_some_and(|b| b.mine && b.emp)));
        let repel = sim::ship::Input {
            repel: true,
            ..sim::ship::Input::NONE
        };
        g.run_tick(repel);
        let mut burst = false;
        for _ in 0..400 {
            g.run_tick(sim::ship::Input::NONE);
            for e in std::mem::take(&mut g.events) {
                if let sim::world::Event::Explosion(x) = e {
                    burst |= explosion_look(&x.kind).map(|l| l.0) == Some(Effect::EmpExplosion);
                }
            }
        }
        assert!(burst, "the EMP burst is drawn where the mine hits the wall");
    }

    #[test]
    fn firing_sounds() {
        let b = |level| {
            WeaponKind::Bullet(BulletWeapon {
                level,
                multi: false,
                link: None,
            })
        };
        assert_eq!(fire_sound(&b(0), false), Some(Sfx::Gun1));
        assert_eq!(fire_sound(&b(2), false), Some(Sfx::Gun3));
        let bomb = BombWeapon::new(1, false, false, 0);
        assert_eq!(fire_sound(&WeaponKind::Bomb(bomb), false), Some(Sfx::Bomb2));
        assert_eq!(fire_sound(&WeaponKind::Bomb(bomb), true), Some(Sfx::Ebomb2));
        let mine = BombWeapon::new(0, true, false, 0);
        assert_eq!(
            fire_sound(&WeaponKind::ProximityBomb(mine), false),
            Some(Sfx::Mine1)
        );
        assert_eq!(fire_sound(&WeaponKind::Repel, false), Some(Sfx::Repel));
    }

    #[test]
    fn indicator_frames() {
        let mut s = sim::ship::Ship::spawn(&sim::settings::ShipSettings::default(), 0, 0);
        s.guns = 2;
        assert_eq!(gun_icon(&s), Some(1));
        s.capability = flags::MULTIFIRE | flags::BOUNCING_BULLETS;
        s.multifire = true;
        assert_eq!(gun_icon(&s), Some(3 + 9 + 1));
        s.bombs = 3;
        s.capability = flags::PROXIMITY;
        s.shrapnel = 4;
        assert_eq!(bomb_icon(&s), Some(18 + 9 + 2));
        s.bombs = 0;
        assert_eq!(bomb_icon(&s), None);
    }

    #[test]
    fn camera_shake_fades_over_jitter_time() {
        // SVS JitterTime 72: shakes for 0.72 s, up to 0.72 tiles (11.5 px).
        assert_eq!(jitter_offset(1000, 1000 - 72, 72), (0.0, 0.0));
        assert_eq!(jitter_offset(1000, 1000, 0), (0.0, 0.0));
        let mut biggest: f32 = 0.0;
        for t in 0..72 {
            let (x, y) = jitter_offset(1000 + t, 1000, 72);
            assert!(x.abs() <= 11.52 && y.abs() <= 11.52);
            biggest = biggest.max(x.abs());
        }
        assert!(biggest > 5.0);
        // Long JitterTime: the reach stops at 2 tiles.
        for t in 0..10 {
            let (x, _) = jitter_offset(5000 + t, 5000, 1000);
            assert!(x.abs() <= 32.0);
        }
    }
}
