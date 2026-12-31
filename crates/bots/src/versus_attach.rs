//! Attaching in Team versus (owner, 2026-12-30): pilots attach to a teammate
//! after a respawn to be back in the fight quickly, and somebody hunting an
//! enemy asks the others to attach to him.
//!
//! Attaching costs two thirds of the energy, so they do it out of reach of
//! the enemy, let go soon, and are careful with their last life.

use crate::nodes::{dist2, me, pos, target, tiles};
use crate::perceive::{can_see, is_enemy};
use crate::tree::{Ctx, Status, Timer};
use sim::ship::flags;
use sim::world::World;
use Status::{Failure, Success};

/// Who asked his team to attach to him.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Call {
    carrier: u16,
    team: u16,
    /// Only this pilot.
    only: Option<u16>,
    until: u32,
    came: Vec<u16>,
}

/// What the teams' pilots asked each other for.
#[derive(Default)]
pub struct Calls {
    list: Vec<Call>,
    /// The tick of each team's last call by a bot.
    asked: Vec<(u16, u32)>,
    /// Lines for the team chat: (team, who, text).
    pub said: Vec<(u16, u16, String)>,
}

/// Ticks a person's call stands, and a bot's.
const CALL: u32 = 1500;
const BOT_CALL: u32 = 800;
/// Ticks between two calls by bots of one team.
const ASK_AGAIN: u32 = 2500;
/// An enemy this near (tiles): fight him, don't leave.
const BUSY: i64 = 30;
/// Attaching is worth it when a teammate is this much nearer to the enemy.
const SAVES: i64 = 45;
/// How near the enemy may be to whom one attaches to unasked: not so near
/// that one arrives with a third of the energy in the middle of it.
const NOT_NEARER: i64 = 16;
const NOT_NEARER_LAST: i64 = 28;
const NOT_FURTHER: i64 = 70;
/// Ticks on a teammate: unasked he is slowed down for a moment only.
const RIDE: u32 = 100;
const RIDE_ASKED: u32 = 400;

/// Tiles to the nearest enemy of `id` that the radar shows.
fn enemy_from(w: &World, id: u16) -> Option<i64> {
    let at = pos(&w.players[id as usize]);
    (w.players.iter())
        .filter(|p| is_enemy(w, id, p.id) && p.ship.status & flags::STEALTH == 0)
        .map(|p| dist2(at, pos(p)))
        .min()
        .map(|d| (d as f64).sqrt() as i64 / sim::UNITS_PER_TILE)
}

fn busy(w: &World, id: u16) -> bool {
    let at = pos(&w.players[id as usize]);
    (w.players.iter())
        .any(|p| is_enemy(w, id, p.id) && dist2(at, pos(p)) <= tiles(BUSY) && can_see(w, id, p.id))
}

fn flies(w: &World, id: u16) -> bool {
    (w.players.get(id as usize))
        .is_some_and(|p| !p.left && p.in_game && !p.spectating && !p.is_dead())
}

/// Whether `id` could attach to somebody now.
fn ready(w: &World, id: u16) -> bool {
    let p = &w.players[id as usize];
    flies(w, id)
        && p.attached_to.is_none()
        && p.ship.energy >= p.ship.max_energy
        && p.ship.bounty >= w.ships[p.kind.index()].weapons.attach_bounty
        && w.turrets_of(id).is_empty()
}

/// Whether `carrier` can take one more.
fn has_room(w: &World, carrier: u16) -> bool {
    let p = &w.players[carrier as usize];
    let limit = w.ships[p.kind.index()].weapons.turret_limit.max(0) as usize;
    flies(w, carrier) && p.attached_to.is_none() && w.turrets_of(carrier).len() < limit
}

fn energy(w: &World, id: u16) -> u64 {
    let s = &w.players[id as usize].ship;
    u64::from(s.energy) * 100 / u64::from(s.max_energy.max(1))
}

fn lives(c: &Ctx, id: u16) -> u32 {
    let l = c
        .cache
        .versus
        .as_ref()
        .and_then(|v| v.lives.get(id as usize));
    l.copied().unwrap_or(0)
}

/// On a teammate: stay a moment, then let go. Failure when on nobody.
pub fn ride(c: &mut Ctx) -> Status {
    let p = me(c);
    let Some(carrier) = p.attached_to else {
        return Failure;
    };
    for call in c
        .cache
        .calls
        .list
        .iter_mut()
        .filter(|k| k.carrier == carrier)
    {
        if !call.came.contains(&c.me) {
            call.came.push(c.me);
        }
    }
    let near = enemy_from(c.world, c.me).is_some_and(|d| d <= 22);
    // The next one who was asked waits for the place.
    let others = c.cache.calls.list.iter().any(|call| {
        call.carrier == carrier
            && call.only.is_none()
            && (c.world.players.iter()).any(|o| {
                o.id != c.me
                    && o.id != carrier
                    && o.frequency == call.team
                    && !call.came.contains(&o.id)
                    && ready(c.world, o.id)
            })
    });
    let left = c.bb.timer(Timer::Spare1);
    let let_go =
        left == 0 || near || energy(c.world, c.me) >= 70 || others && left + 60 <= RIDE_ASKED;
    if let_go {
        c.bb.wish.attach = Some(c.me);
        c.bb.set_timer(Timer::Attach, 1000);
    }
    Success
}

/// Attach to a teammate: to who asked for it, else to one nearer to the
/// enemy when we are far from everything, as after a respawn.
pub fn reinforce(c: &mut Ctx) -> Status {
    if c.bb.timer(Timer::Spare2) > 0 || !ready(c.world, c.me) || busy(c.world, c.me) {
        return Failure;
    }
    let (w, id, team) = (c.world, c.me, me(c).frequency);
    let here = pos(me(c));
    let tick = w.tick;
    c.cache
        .calls
        .list
        .retain(|k| (k.until.wrapping_sub(tick) as i32) > 0);
    let called = c.cache.calls.list.iter_mut().find(|k| {
        k.team == team
            && k.carrier != id
            && k.only.is_none_or(|o| o == id)
            && !k.came.contains(&id)
            && w.players[k.carrier as usize].frequency == team
            && has_room(w, k.carrier)
    });
    if let Some(k) = called {
        let to = k.carrier;
        if dist2(pos(&w.players[to as usize]), here) > tiles(20) {
            return press(c, to, RIDE_ASKED);
        }
        // Near enough already: he flies there.
        k.came.push(id);
        return Failure;
    }
    if c.bb.timer(Timer::Attach) > 0 {
        return Failure;
    }
    let Some(mine) = enemy_from(w, id) else {
        return Failure;
    };
    let nearest = if lives(c, id) == 1 {
        NOT_NEARER_LAST
    } else {
        NOT_NEARER
    };
    let best = (w.players.iter())
        .filter(|o| o.id != id && o.frequency == team && has_room(w, o.id) && energy(w, o.id) >= 40)
        .filter_map(|o| Some((enemy_from(w, o.id)?, o.id)))
        .filter(|(d, _)| (nearest..=NOT_FURTHER).contains(d) && d + SAVES <= mine)
        .min();
    match best {
        Some((_, to)) => press(c, to, RIDE),
        None => Failure,
    }
}

fn press(c: &mut Ctx, to: u16, ride: u32) -> Status {
    c.bb.wish.attach = Some(to);
    c.bb.set_timer(Timer::Spare1, ride);
    // (Refused, by antiwarp say: not at once again.)
    c.bb.set_timer(Timer::Spare2, 50);
    Success
}

/// Hunting an enemy with nobody near to help: ask for it. Never stops
/// anything else.
pub fn ask(c: &mut Ctx) -> Status {
    let (w, id, team) = (c.world, c.me, me(c).frequency);
    let Some(t) = target(c) else { return Success };
    let (here, there) = (pos(me(c)), pos(t));
    let far = dist2(here, there);
    if !(tiles(14)..=tiles(50)).contains(&far)
        || energy(w, id) < 50
        || !has_room(w, id)
        || !(lives(c, t.id) == 1 || energy(w, t.id) < 60)
    {
        return Success;
    }
    let mut any = false;
    for o in w
        .players
        .iter()
        .filter(|o| o.id != id && o.frequency == team && flies(w, o.id))
    {
        if dist2(pos(o), here) <= tiles(40) {
            return Success; // Help enough.
        }
        any |= ready(w, o.id) && !busy(w, o.id);
    }
    let calls = &mut c.cache.calls;
    let again = (calls.asked.iter()).any(|a| a.0 == team && w.tick.wrapping_sub(a.1) < ASK_AGAIN);
    if !any || again || calls.list.iter().any(|k| k.team == team) {
        return Success;
    }
    calls.asked.retain(|a| a.0 != team);
    calls.asked.push((team, w.tick));
    let ship = t.kind.section_name();
    calls
        .said
        .push((team, id, format!("Attach to me! I'm after their {ship}.")));
    calls.list.push(Call {
        carrier: id,
        team,
        only: None,
        until: w.tick.wrapping_add(BOT_CALL),
        came: Vec::new(),
    });
    Success
}

/// What a line on team chat asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Asked {
    Attach { only: Option<u16>, to: Option<u16> },
    Detach,
}

/// `bots`: the sender's teammates who are bots. A name may be cut down to
/// its first three letters, as in Warzone.
fn asks(text: &str, bots: &[(u16, String)]) -> Option<Asked> {
    let text = text.to_lowercase();
    let words: Vec<&str> = (text.split(|c: char| !(c.is_alphanumeric() || c == '\'')))
        .filter(|w| !w.is_empty())
        .collect();
    if words.len() > 10 {
        return None;
    }
    if words.contains(&"detach") {
        return Some(Asked::Detach);
    }
    let attach = ["attach", "attatch", "atach", "atch", "att"];
    let at = words.iter().position(|w| attach.contains(w))?;
    // ("Can I attach?", "don't attach".)
    let not = ["i", "i'm", "im", "i'll", "don't", "dont", "not", "never"];
    if words[..at].iter().any(|w| not.contains(w)) {
        return None;
    }
    let bot = |w: &str| {
        let fits = |n: &str| n == w || w.chars().count() == 3 && n.starts_with(w);
        let mut m = bots.iter().filter(|b| fits(&b.1.to_lowercase()));
        m.next().filter(|_| m.next().is_none()).map(|b| b.0)
    };
    let (mut only, mut to) = (None, None);
    for (i, w) in words.iter().enumerate() {
        if let Some(b) = bot(w) {
            if i > 0 && words[i - 1] == "to" {
                to = Some(b);
            } else {
                only = Some(b);
            }
        }
    }
    Some(Asked::Attach { only, to })
}

impl Calls {
    pub fn clear(&mut self) {
        self.list.clear();
        self.asked.clear();
    }

    /// A person's line on team chat. Returns the riders to let go.
    pub fn hear(&mut self, w: &World, sender: u16, bots: &[(u16, String)], text: &str) -> Vec<u16> {
        let team = w.players[sender as usize].frequency;
        let (only, to) = match asks(text, bots) {
            None => return Vec::new(),
            Some(Asked::Detach) => {
                self.list.retain(|k| k.carrier != sender);
                let on = w.turrets_of(sender);
                return on
                    .into_iter()
                    .filter(|r| bots.iter().any(|b| b.0 == *r))
                    .collect();
            }
            Some(Asked::Attach { only, to }) => (only, to.unwrap_or(sender)),
        };
        if !flies(w, to) || bots.is_empty() {
            return Vec::new();
        }
        self.list.retain(|k| k.team != team);
        self.list.push(Call {
            carrier: to,
            team,
            only,
            until: w.tick.wrapping_add(CALL),
            came: Vec::new(),
        });
        // One of them answers.
        let asked =
            |b: &&(u16, String)| b.0 != to && only.is_none_or(|o| o == b.0) && flies(w, b.0);
        let limit = w.ships[w.players[to as usize].kind.index()]
            .weapons
            .turret_limit;
        let free = |id: u16| ready(w, id) && !busy(w, id);
        let who = (bots.iter().filter(asked)).max_by_key(|b| (free(b.0), energy(w, b.0)));
        let Some(&(who, _)) = who else {
            return Vec::new();
        };
        let text = if limit <= 0 {
            "Nobody can attach to that ship here."
        } else if free(who) {
            "Coming!"
        } else if busy(w, who) {
            "Busy here, I'll come when I can."
        } else {
            "Low on energy, I'll come as soon as I'm full."
        };
        self.said.push((team, who, text.into()));
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_line_asks_for() {
        let bots = [(4, "Rigel".to_owned()), (5, "Vega".to_owned())];
        let a = |t: &str| asks(t, &bots);
        let all = Some(Asked::Attach {
            only: None,
            to: None,
        });
        for t in [
            "attach",
            "Attach!",
            "attach to me",
            "guys attach pls",
            "att",
            "can you attach to me?",
            "attach to me, i'm hunting",
        ] {
            assert_eq!(a(t), all, "{t}");
        }
        let one = Some(Asked::Attach {
            only: Some(4),
            to: None,
        });
        for t in ["rigel attach", "rig, attach to me", "attach rigel"] {
            assert_eq!(a(t), one, "{t}");
        }
        assert_eq!(
            a("attach to vega"),
            Some(Asked::Attach {
                only: None,
                to: Some(5)
            })
        );
        assert_eq!(a("detach"), Some(Asked::Detach));
        for t in [
            "can i attach?",
            "don't attach",
            "nice shot",
            "i'm going to attach",
            "attention",
        ] {
            assert_eq!(a(t), None, "{t}");
        }
    }
}
