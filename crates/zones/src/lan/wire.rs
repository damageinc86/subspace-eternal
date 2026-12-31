//! Between the world and the messages, for both sides: the players'
//! computers ([`super::session`]) and the beacon ([`super::host`]).

use modes::turf::View;
use modes::wasp::stats as wasp;
use net::msg::{self, FlagNews, Position, Round, Said};
use sim::duty::StrikeKind;
use sim::flaggame::FlagState;
use sim::player::{Player, Score};
use sim::remote::{Items, RemoteState, Shot, ToldStrike};
use sim::settings::ShipKind;
use sim::weapon::{BombWeapon, BulletWeapon, WeaponKind};
use sim::world::Event;
use sim::UNITS_PER_PIXEL;

/// Positions at most this often, whatever the settings say (nullspace).
const FASTEST: i64 = 5;
/// The most a ship is moved ahead for its position's age.
const OLDEST: i32 = 100;
/// Shots older than this are not worth showing.
const OLDEST_SHOT: i32 = 1000;

/// Ticks between a ship's positions in an arena with these settings.
pub fn position_wait(cfg: &sim::cfg::Cfg) -> u32 {
    cfg.number("Misc", "SendPositionDelay")
        .map_or(FASTEST as u32, |n| n.clamp(FASTEST, 100) as u32)
}

/// How long ago `time` was at `now`, as far as we make up for it.
pub fn age(now: u32, time: u32) -> u32 {
    (now.wrapping_sub(time) as i32).clamp(0, OLDEST) as u32
}

/// How far a shot has come. `None`: too old to begin with; but a mine still
/// lies there.
pub fn shot_age(now: u32, s: &msg::Shot) -> Option<u32> {
    let age = (now.wrapping_sub(s.time) as i32).max(0);
    let oldest = if s.weapon.kind == REPEL {
        OLDEST
    } else {
        OLDEST_SHOT
    };
    (age <= oldest || is_mine(s)).then_some(age.min(oldest) as u32)
}

/// Ticks from `now` until `until`; `None` when it is past.
pub fn left(now: u32, until: u32) -> Option<u32> {
    let left = until.wrapping_sub(now) as i32;
    (left > 0).then_some(left as u32)
}

pub fn flying(p: &Player) -> msg::Flying {
    msg::Flying {
        ship: p.kind.index() as u8,
        freq: p.frequency,
        spectating: p.spectating,
        entries: p.entries,
    }
}

pub fn kind(ship: u8) -> ShipKind {
    ShipKind::ALL
        .get(ship as usize)
        .copied()
        .unwrap_or(ShipKind::Warbird)
}

fn small(v: i64) -> i16 {
    v.clamp(i16::MIN.into(), i16::MAX.into()) as i16
}

/// Tells the others where one ship is, as often as they need it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Teller {
    /// The time of the last position.
    last: Option<u32>,
    last_flash: u32,
}

impl Teller {
    /// The next position is an arrival again (another ship, a death).
    pub fn again(&mut self) {
        self.last = None;
    }

    /// Its position is due now, however new the last one is.
    pub fn soon(&mut self) {
        self.last = self.last.map(|t| t.wrapping_sub(1000));
    }

    /// The ship's position at `time`, when it is due. An arrival (`flash`)
    /// must not get lost.
    pub fn tell(&mut self, p: &Player, mut time: u32, wait: u32) -> Option<Position> {
        // A new flash: it appeared or warped since we last looked.
        let flash = p.flash_ticks > self.last_flash;
        self.last_flash = p.flash_ticks;
        if !p.in_game || p.is_dead() || p.spectating || p.left {
            return None;
        }
        if let Some(last) = self.last {
            let since = time.wrapping_sub(last) as i32;
            if !flash && since < wait as i32 {
                return None;
            }
            // Always newer than the last one (nullspace).
            if since <= 0 {
                time = last.wrapping_add(1);
            }
        }
        let flash = flash || self.last.is_none();
        self.last = Some(time);
        let s = &p.ship;
        let items = [
            s.repels, s.bursts, s.decoys, s.thors, s.bricks, s.rockets, s.portals,
        ];
        Some(Position {
            time,
            x: small(s.x / UNITS_PER_PIXEL),
            y: small(s.y / UNITS_PER_PIXEL),
            vx: small(s.vx),
            vy: small(s.vy),
            direction: s.direction() as u8,
            status: s.status,
            flash,
            energy: s.energy_points().min(65_535) as u16,
            bounty: s.bounty,
            items: (items.iter().rev()).fold(0, |all, &n| all << 4 | u32::from(n.min(15)))
                | u32::from(s.super_ticks > 0) << 28
                | u32::from(s.shield_ticks > 0) << 29,
            warps: 0,
        })
    }
}

pub fn state(at: &Position) -> RemoteState {
    let n = |i: u32| (at.items >> (4 * i) & 15) as u8;
    RemoteState {
        x: at.x.into(),
        y: at.y.into(),
        vx: at.vx.into(),
        vy: at.vy.into(),
        direction: at.direction,
        status: at.status,
        flash: at.flash,
        energy: at.energy.into(),
        bounty: at.bounty,
        items: Items {
            repels: n(0),
            bursts: n(1),
            decoys: n(2),
            thors: n(3),
            bricks: n(4),
            rockets: n(5),
            portals: n(6),
            super_power: at.items >> 28 & 1 != 0,
            shields: at.items >> 29 & 1 != 0,
        },
    }
}

pub fn death(p: &Player, killer: u16, time: u32) -> msg::Death {
    let s = &p.ship;
    msg::Death {
        time,
        killer,
        x: small(s.x / UNITS_PER_PIXEL),
        y: small(s.y / UNITS_PER_PIXEL),
        vx: small(s.vx),
        vy: small(s.vy),
        bounty: s.bounty,
    }
}

pub fn dead_state(d: &msg::Death) -> RemoteState {
    RemoteState {
        x: d.x.into(),
        y: d.y.into(),
        vx: d.vx.into(),
        vy: d.vy.into(),
        direction: 0,
        status: 0,
        flash: false,
        energy: 0,
        bounty: d.bounty,
        items: Items::default(),
    }
}

const MULTI: u8 = 1;
const MINE: u8 = 2;
const EMP: u8 = 4;
const BOUNCING: u8 = 8;
const REPEL: u8 = 4;

/// A mine stays: it must not get lost on the way.
pub fn is_mine(s: &msg::Shot) -> bool {
    s.weapon.flags & MINE != 0
}

/// Who is told of a shot (ASSS `core/game.c`, `wpnrange`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    All,
    Bullet,
    Weapon,
}

pub fn reach(s: &msg::Shot) -> Reach {
    match s.weapon.kind {
        _ if is_mine(s) => Reach::All,
        0 | 1 => Reach::Bullet,
        // A thor goes through walls, across the map.
        7 => Reach::All,
        _ => Reach::Weapon,
    }
}

pub fn weapon(kind: &WeaponKind) -> Option<msg::Weapon> {
    let bullet = |kind, b: &BulletWeapon| msg::Weapon {
        kind,
        level: b.level,
        flags: if b.multi { MULTI } else { 0 },
        ..Default::default()
    };
    let bomb = |kind, b: &BombWeapon| {
        let flag = |on, f| if on { f } else { 0 };
        msg::Weapon {
            kind,
            level: b.level,
            flags: flag(b.mine, MINE) | flag(b.emp, EMP) | flag(b.shrapnel_bouncing, BOUNCING),
            shrapnel: b.shrapnel_count,
            shrapnel_level: b.shrapnel_level,
            bounces: b.remaining_bounces.min(255) as u8,
            seed: b.rng_seed,
        }
    };
    let plain = |kind, level| msg::Weapon {
        kind,
        level,
        ..Default::default()
    };
    Some(match kind {
        WeaponKind::Bullet(b) => bullet(0, b),
        WeaponKind::BouncingBullet(b) => bullet(1, b),
        WeaponKind::Bomb(b) => bomb(2, b),
        WeaponKind::ProximityBomb(b) => bomb(3, b),
        WeaponKind::Repel => plain(REPEL, 0),
        WeaponKind::Decoy { rotation } => plain(5, *rotation),
        WeaponKind::Burst { active } => plain(6, u8::from(*active)),
        WeaponKind::Thor(b) => bomb(7, b),
        // Comes out of bombs, on every computer by itself.
        WeaponKind::Shrapnel { .. } => return None,
    })
}

/// `None`: no weapon we know.
fn weapon_kind(w: &msg::Weapon) -> Option<WeaponKind> {
    let on = |f| w.flags & f != 0;
    let bullet = BulletWeapon {
        level: w.level.min(3),
        multi: on(MULTI),
        link: None,
    };
    let bomb = BombWeapon {
        shrapnel_count: w.shrapnel.min(31),
        shrapnel_level: w.shrapnel_level.min(2),
        shrapnel_bouncing: on(BOUNCING),
        rng_seed: w.seed,
        ..BombWeapon::new(w.level.min(3), on(MINE), on(EMP), w.bounces.into())
    };
    Some(match w.kind {
        0 => WeaponKind::Bullet(bullet),
        1 => WeaponKind::BouncingBullet(bullet),
        2 => WeaponKind::Bomb(bomb),
        3 => WeaponKind::ProximityBomb(bomb),
        REPEL => WeaponKind::Repel,
        5 => WeaponKind::Decoy {
            rotation: w.level % 40,
        },
        6 => WeaponKind::Burst {
            active: w.level != 0,
        },
        7 => WeaponKind::Thor(bomb),
        _ => return None,
    })
}

/// A shot fired in a world now at tick `tick`, on the server's clock `now`.
pub fn shot(s: &Shot, tick: u32, now: u32) -> Option<msg::Shot> {
    Some(msg::Shot {
        time: now.wrapping_sub(tick.wrapping_sub(s.tick)),
        x: small(s.x),
        y: small(s.y),
        vx: small(s.vx),
        vy: small(s.vy),
        direction: s.direction,
        harmless: s.harmless,
        weapon: weapon(&s.kind)?,
    })
}

pub fn sim_shot(player: u16, s: &msg::Shot) -> Option<Shot> {
    Some(Shot {
        player,
        kind: weapon_kind(&s.weapon)?,
        x: s.x.into(),
        y: s.y.into(),
        vx: s.vx.into(),
        vy: s.vy.into(),
        direction: s.direction,
        harmless: s.harmless,
        tick: 0,
    })
}

/// An attack from this computer, on the server's clock.
pub fn strike(s: &ToldStrike, tick: u32, now: u32) -> msg::Strike {
    msg::Strike {
        time: now.wrapping_sub(tick.wrapping_sub(s.tick)),
        kind: s.kind as u8,
        x: small(s.x),
        y: small(s.y),
        direction: s.direction,
        ready_in: s.ready_in.min(u16::MAX.into()) as u16,
    }
}

/// The same for player `player` of this world.
pub fn sim_strike(player: u16, s: &msg::Strike) -> ToldStrike {
    ToldStrike {
        player,
        kind: match s.kind {
            0 => StrikeKind::Dash,
            1 => StrikeKind::Mace,
            2 => StrikeKind::Sword,
            _ => StrikeKind::Laser,
        },
        x: s.x.into(),
        y: s.y.into(),
        direction: s.direction,
        ready_in: s.ready_in.into(),
        tick: 0,
    }
}

/// Killer Wasp's numbers travel as Base Duel's do.
pub fn wasp_stats(t: &wasp::Table) -> msg::Stats {
    let line = |l: &wasp::Line| {
        let mut counts = [0; 12];
        counts[..11].copy_from_slice(&l.counts());
        msg::StatLine {
            id: l.id,
            name: l.name.clone(),
            team: l.team,
            counts,
            left_arena: l.left,
            ..Default::default()
        }
    };
    msg::Stats {
        ticks: t.ticks,
        winner: t.winner,
        lines: t.lines.iter().map(line).collect(),
    }
}

pub fn wasp_table(s: msg::Stats) -> wasp::Table {
    wasp::Table {
        ticks: s.ticks.min(1 << 24),
        winner: s.winner.filter(|w| *w < 2),
        lines: (s.lines.into_iter())
            .filter(|l| l.team < 2)
            .map(|l| {
                let mut n = [0; 11];
                for (n, c) in n.iter_mut().zip(l.counts) {
                    *n = c.min(1 << 24);
                }
                let mut line = wasp::Line {
                    id: l.id,
                    name: l.name,
                    team: l.team,
                    left: l.left_arena,
                    ..Default::default()
                };
                line.set_counts(n);
                line
            })
            .collect(),
    }
}

pub fn flag(f: &FlagState) -> msg::Flag {
    match *f {
        FlagState::OnMap { x, y, owner } => msg::Flag::OnMap {
            x: x.clamp(0, 1023) as u16,
            y: y.clamp(0, 1023) as u16,
            owner,
        },
        FlagState::Carried { player } => msg::Flag::Carried(player),
    }
}

/// `here`: a server id's player here. A carrier we don't know: nobody.
pub fn flag_state(f: &msg::Flag, here: impl Fn(u16) -> Option<u16>) -> FlagState {
    match *f {
        msg::Flag::OnMap { x, y, owner } => FlagState::OnMap {
            x: x.into(),
            y: y.into(),
            owner,
        },
        msg::Flag::Carried(id) => FlagState::Carried {
            player: here(id).unwrap_or(u16::MAX),
        },
    }
}

/// The flag game's news in a world event.
pub fn news(e: &Event) -> Option<FlagNews> {
    Some(match *e {
        Event::FlagsAppeared { count } => FlagNews::Appeared { count },
        Event::FlagTaken { player, flag } => FlagNews::Taken { player, flag },
        Event::FlagClaimed { flag, player, team } => FlagNews::Claimed {
            player,
            flag: flag as u16,
            team,
        },
        Event::FlagsDropped { player, count } => FlagNews::Dropped { player, count },
        Event::FlagsTransferred { from, to, count } => FlagNews::Transferred { from, to, count },
        Event::FlagGameWon { frequency, points } => FlagNews::Won {
            team: frequency,
            points,
        },
        Event::FlagGameReset => FlagNews::Reset,
        Event::PeriodicReward { team, points } => FlagNews::Reward { team, points },
        _ => return None,
    })
}

pub fn news_event(n: &FlagNews, here: impl Fn(u16) -> Option<u16>) -> Option<Event> {
    Some(match *n {
        FlagNews::Appeared { count } => Event::FlagsAppeared { count },
        FlagNews::Taken { player, flag } => Event::FlagTaken {
            player: here(player)?,
            flag,
        },
        FlagNews::Claimed { player, flag, team } => Event::FlagClaimed {
            flag: flag.into(),
            player: here(player)?,
            team,
        },
        FlagNews::Dropped { player, count } => Event::FlagsDropped {
            player: here(player)?,
            count,
        },
        FlagNews::Transferred { from, to, count } => Event::FlagsTransferred {
            from: here(from)?,
            to: here(to)?,
            count,
        },
        FlagNews::Won { team, points } => Event::FlagGameWon {
            frequency: team,
            points,
        },
        FlagNews::Reset => Event::FlagGameReset,
        FlagNews::Reward { team, points } => Event::PeriodicReward { team, points },
    })
}

pub fn score(s: &Score) -> msg::Score {
    msg::Score {
        points: s.points,
        kill_points: s.kill_points,
        wins: s.wins,
        losses: s.losses,
    }
}

pub fn sim_score(s: &msg::Score) -> Score {
    Score {
        points: s.points,
        kill_points: s.kill_points,
        // Room to count on.
        wins: s.wins.min(u32::MAX / 2),
        losses: s.losses.min(u32::MAX / 2),
    }
}

pub fn round(v: &View) -> Round {
    Round {
        playing: v.playing,
        holder: v.holder,
        left: v.left,
        claim: v.claim,
        between: v.between,
        countdown: v.countdown.map(|n| n.min(65_535) as u16),
        winner: v.winner,
    }
}

pub fn view(r: &Round) -> View {
    View {
        playing: r.playing,
        holder: r.holder,
        left: r.left,
        claim: r.claim,
        between: r.between,
        countdown: r.countdown.map(u32::from),
        winner: r.winner,
    }
}

pub fn duel(s: &modes::duel::Show) -> msg::Match {
    msg::Match {
        phase: s.phase,
        score: s.score,
        base: s.base,
        ticks: s.ticks,
    }
}

pub fn duel_shown(m: &msg::Match) -> modes::duel::Show {
    modes::duel::Show {
        phase: m.phase,
        // Room to count on.
        score: m.score.map(|n| n.min(u32::MAX / 2)),
        base: m.base,
        ticks: m.ticks.min(u32::MAX / 2),
    }
}

pub fn crowns(s: &modes::king::Show) -> msg::Crowns {
    msg::Crowns {
        playing: s.playing,
        crowns: s.crowns.clone(),
        time: s.time,
        deaths: s.deaths,
        kills: s.kills,
    }
}

pub fn crowns_shown(c: msg::Crowns) -> modes::king::Show {
    modes::king::Show {
        playing: c.playing,
        crowns: c.crowns,
        time: c.time,
        deaths: c.deaths,
        kills: c.kills,
    }
}

pub fn stats(t: &modes::stats::Table) -> msg::Stats {
    msg::Stats {
        ticks: t.ticks,
        winner: t.winner,
        lines: (t.lines.iter())
            .map(|l| msg::StatLine {
                id: l.id,
                name: l.name.clone(),
                team: l.team,
                counts: [
                    l.st, l.k, l.d, l.tk, l.ks, l.ks_count, l.kse, l.att, l.atby, l.rep, l.brst,
                    l.ticks,
                ],
                given: l.dg,
                taken: l.dt,
                bounty: l.bounty,
                left_fight: l.left_fight,
                left_arena: l.left_arena,
            })
            .collect(),
    }
}

pub fn table(s: msg::Stats) -> modes::stats::Table {
    // Numbers get added up: nothing absurd.
    let n = |v: u32| v.min(1 << 20);
    let big = |v: u64| v.min(1 << 40);
    modes::stats::Table {
        ticks: s.ticks.min(1 << 24),
        winner: s.winner.filter(|w| *w < 2),
        lines: (s.lines.into_iter())
            .filter(|l| l.team < 2)
            .map(|l| {
                let [st, k, d, tk, ks, ks_count, kse, att, atby, rep, brst, ticks] = l.counts;
                modes::stats::Line {
                    id: l.id,
                    name: l.name,
                    team: l.team,
                    st: n(st),
                    k: n(k),
                    d: n(d),
                    tk: n(tk),
                    ks: n(ks),
                    ks_count: n(ks_count),
                    kse: n(kse),
                    dg: big(l.given),
                    dt: big(l.taken),
                    att: n(att),
                    atby: n(atby),
                    rep: n(rep),
                    brst: n(brst),
                    ticks: ticks.min(1 << 24),
                    bounty: l.bounty,
                    left_fight: l.left_fight,
                    left_arena: l.left_arena,
                }
            })
            .collect(),
    }
}

/// `None`: it isn't for everybody, or not told over the network yet (the end
/// of a Team versus match, which is played alone so far).
pub fn said(o: &modes::Out) -> Option<Said> {
    Some(match o {
        modes::Out::Message { text, sound } => Said::Message {
            text: text.clone(),
            sound: sound.map(u16::from),
        },
        modes::Out::Countdown(n) => Said::Countdown(*n),
        modes::Out::RoundWon { team } => Said::RoundWon { team: *team },
        modes::Out::RoundStarted => Said::RoundStarted,
        modes::Out::DuelCountdown { slot, seconds } => Said::DuelCountdown {
            slot: *slot as u8,
            seconds: *seconds,
        },
        modes::Out::Announce { slot, text } => Said::Announce {
            slot: *slot as u8,
            text: text.clone(),
        },
        modes::Out::Tag { player } => Said::Tag { player: *player },
        modes::Out::MatchWon { team } => Said::MatchWon { team: *team },
        modes::Out::CrownsGiven { pilots } => Said::CrownsGiven {
            pilots: pilots.clone(),
        },
        modes::Out::Crown { player, on, cause } => Said::Crown {
            player: *player,
            on: *on,
            cause: *cause as u8,
        },
        modes::Out::KingWon { winners, points } => Said::KingWon {
            winners: winners.clone(),
            points: *points,
        },
        modes::Out::Private { .. } | modes::Out::MatchDrawn => return None,
    })
}

/// `None`: about a picture this game doesn't know.
pub fn mode_out(s: Said) -> Option<modes::Out> {
    let slot = modes::baseduel::GraphicSlot::from_number;
    Some(match s {
        Said::Message { text, sound } => modes::Out::Message {
            text,
            sound: sound.map(|n| n as u8),
        },
        Said::Countdown(n) => modes::Out::Countdown(n),
        Said::RoundWon { team } => modes::Out::RoundWon { team },
        Said::RoundStarted => modes::Out::RoundStarted,
        Said::DuelCountdown { slot: n, seconds } => modes::Out::DuelCountdown {
            slot: slot(n)?,
            seconds,
        },
        Said::Announce { slot: n, text } => modes::Out::Announce {
            slot: slot(n)?,
            text,
        },
        Said::Tag { player } => modes::Out::Tag { player },
        Said::MatchWon { team } => modes::Out::MatchWon { team },
        Said::CrownsGiven { pilots } => modes::Out::CrownsGiven { pilots },
        Said::Crown { player, on, cause } => modes::Out::Crown {
            player,
            on,
            cause: *modes::king::Cause::ALL.get(cause as usize)?,
        },
        Said::KingWon { winners, points } => modes::Out::KingWon { winners, points },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// (ASSS `core/game.c`.)
    #[test]
    fn who_is_told_of_a_shot() {
        use sim::weapon::{BombWeapon, BulletWeapon, WeaponKind as W};
        let told = |k: W| {
            let weapon = weapon(&k).unwrap();
            reach(&msg::Shot {
                weapon,
                ..Default::default()
            })
        };
        let bullet = BulletWeapon {
            level: 0,
            multi: false,
            link: None,
        };
        let bomb = |mine| BombWeapon::new(0, mine, false, 0);
        assert_eq!(told(W::Bullet(bullet)), Reach::Bullet);
        assert_eq!(told(W::BouncingBullet(bullet)), Reach::Bullet);
        for k in [
            W::Bomb(bomb(false)),
            W::ProximityBomb(bomb(false)),
            W::Repel,
        ] {
            assert_eq!(told(k), Reach::Weapon);
        }
        for k in [
            W::Bomb(bomb(true)),
            W::ProximityBomb(bomb(true)),
            W::Thor(bomb(false)),
        ] {
            assert_eq!(told(k), Reach::All);
        }
    }

    #[test]
    fn weapons_survive_the_trip() {
        let bullet = BulletWeapon {
            level: 2,
            multi: true,
            link: None,
        };
        let bomb = BombWeapon {
            shrapnel_count: 31,
            shrapnel_level: 1,
            shrapnel_bouncing: true,
            rng_seed: -7,
            ..BombWeapon::new(1, true, true, 3)
        };
        for k in [
            WeaponKind::Bullet(bullet),
            WeaponKind::BouncingBullet(bullet),
            WeaponKind::Bomb(bomb),
            WeaponKind::ProximityBomb(bomb),
            WeaponKind::Repel,
            WeaponKind::Decoy { rotation: 39 },
            WeaponKind::Burst { active: false },
            WeaponKind::Thor(bomb),
        ] {
            assert_eq!(weapon_kind(&weapon(&k).unwrap()), Some(k));
        }
        // A flag can make weapons a level stronger still.
        let strong = WeaponKind::Bullet(BulletWeapon { level: 3, ..bullet });
        assert_eq!(weapon_kind(&weapon(&strong).unwrap()), Some(strong));
        // Nonsense is made harmless or refused.
        let odd = msg::Weapon {
            kind: 2,
            level: 200,
            shrapnel: 255,
            shrapnel_level: 9,
            ..Default::default()
        };
        let Some(WeaponKind::Bomb(b)) = weapon_kind(&odd) else {
            panic!()
        };
        assert_eq!((b.level, b.shrapnel_count, b.shrapnel_level), (3, 31, 2));
        assert_eq!(weapon_kind(&msg::Weapon { kind: 9, ..odd }), None);
    }

    #[test]
    fn items_aboard_are_told() {
        let mut w = sim::world::World::new(sim::map::TileMap::empty());
        w.add_player(ShipKind::Warbird, 0);
        w.step(&[]);
        let p = &mut w.players[0];
        (p.ship.repels, p.ship.bursts, p.ship.portals) = (3, 40, 1);
        p.ship.shield_ticks = 9;
        let at = Teller::default().tell(p, 5, 10).unwrap();
        assert!(at.flash, "the first one is an arrival");
        let i = state(&at).items;
        assert_eq!((i.repels, i.bursts, i.portals, i.thors), (3, 15, 1, 0));
        assert!(i.shields && !i.super_power);
    }
}
