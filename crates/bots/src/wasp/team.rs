//! A team's captain: decides what the team tries, and who does what.

use super::view::{Role, Upgrade, View};
use super::{at, flying};
use crate::zero::math::Vector2f;
use sim::rng::VieRng;
use sim::world::World;
use std::collections::BTreeMap;

/// Ticks between two looks at the match, and how long a plan lasts at least.
const LOOK: u32 = 25;
const PLAN: u32 = 4500;

/// How a team tries to win.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Plan {
    #[default]
    Cargo,
    Fight,
    Freighter,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Job {
    /// Take pods to the hive.
    Haul,
    /// Fetch this upgrade.
    Arm(Upgrade),
    /// Dock at the freighter: to push it, or to block.
    Dock,
    /// The queen's, and the warriors'.
    Hunt,
}

pub struct Captain {
    pub team: u16,
    pub plan: Plan,
    until: u32,
    /// The round's age when he last looked.
    seen: Option<u32>,
    rng: VieRng,
    pub jobs: BTreeMap<u16, Job>,
    /// The enemy who pushes or blocks and must go, soon.
    pub urgent: Option<u16>,
    /// Nobody goes to push before this age of the round.
    push_from: u32,
    /// Whoever docks now is to block.
    pub block: bool,
}

impl Captain {
    pub fn new(team: u16, seed: i32) -> Captain {
        Captain {
            team,
            plan: Plan::Cargo,
            until: 0,
            seen: None,
            rng: VieRng::new(seed),
            jobs: BTreeMap::new(),
            urgent: None,
            push_from: 0,
            block: false,
        }
    }

    pub fn job(&self, id: u16) -> Option<Job> {
        self.jobs.get(&id).copied()
    }

    fn dice(&mut self, n: u32) -> u32 {
        self.rng.next() % n.max(1)
    }

    /// Cargo when the hive is filling, the freighter when it is on its way,
    /// a fight when the enemy's queen is weak; the dice for the rest.
    fn choose(&mut self, v: &View) -> Plan {
        let (f, e) = (self.team, 1 - self.team);
        let pods = v.pods.len() as f32 / 12.0;
        let cargo = if pods < 0.1 {
            0.0
        } else {
            1.0 + 3.0 * v.stock(f)
        };
        let freighter = 1.6 + 6.0 * (v.way(f) - 0.5).max(0.0);
        let fight = 1.0 + 0.8 * (3.0 - v.lives[e as usize] as f32).max(0.0);
        let all = cargo + freighter + fight;
        let dice = self.dice(1000) as f32 / 1000.0 * all;
        if dice < cargo {
            Plan::Cargo
        } else if dice < cargo + freighter {
            Plan::Freighter
        } else {
            Plan::Fight
        }
    }

    pub fn think(&mut self, world: &World, v: &View, bots: &[u16], log: &mut Vec<String>) {
        let Some(age) = v.playing else {
            self.seen = None;
            self.jobs.clear();
            self.urgent = None;
            return;
        };
        let fresh = self.seen.is_none_or(|s| s > age);
        if !fresh && age % LOOK != 0 {
            return;
        }
        self.seen = Some(age);
        let (f, e) = (self.team, 1 - self.team);
        if fresh {
            self.push_from = self.dice(1500);
        }
        if fresh || age >= self.until {
            let plan = self.choose(v);
            if fresh || plan != self.plan {
                log.push(format!("team {f} plans {plan:?}"));
            }
            self.plan = plan;
            self.until = age + PLAN + self.dice(3000);
        }
        // Within reach of a win, nothing else counts.
        if v.stock(f) >= 0.75 && !v.pods.is_empty() {
            self.plan = Plan::Cargo;
        } else if v.way(f) >= 0.62 {
            self.plan = Plan::Freighter;
        }
        let theirs = v.docks[e as usize].who;
        self.urgent = theirs.filter(|_| v.way(e) > 0.72 || v.docks[f as usize].who.is_some());

        let mates: Vec<u16> = world
            .players
            .iter()
            .filter(|p| p.frequency == f && flying(p))
            .map(|p| p.id)
            .collect();
        let mine = |id: &u16| bots.contains(id);
        self.jobs.retain(|id, _| mates.contains(id) && mine(id));
        let mut free = Vec::new();
        let mut fighters = 0;
        for &id in &mates {
            match v.role(id) {
                Role::Worker => {
                    if mine(&id) {
                        free.push(id);
                    }
                }
                r => {
                    fighters += usize::from(r != Role::Queen);
                    if mine(&id) {
                        self.jobs.insert(id, Job::Hunt);
                    }
                }
            }
        }
        let place = |id: u16| at(&world.players[id as usize]);

        // The freighter: one of us at the dock, if that is worth it.
        let dock = v.docks[f as usize];
        let blocked = theirs.is_some();
        let near_enemy = |spot: Vector2f, far: f32| {
            world.players.iter().any(|p| {
                p.frequency == e
                    && flying(p)
                    && v.role(p.id) != Role::Worker
                    && at(p).distance(spot) < far
            })
        };
        let friend_at = |spot: Vector2f, far: f32| {
            mates
                .iter()
                .any(|&id| v.role(id) != Role::Worker && place(id).distance(spot) < far)
        };
        let want = if blocked {
            // To block is to burn, unless a friend kills the pusher.
            v.way(e) > 0.85 || friend_at(v.docks[e as usize].at, 14.0)
        } else if age < self.push_from {
            false
        } else {
            let safe = !near_enemy(dock.at, 12.0);
            match self.plan {
                Plan::Freighter => safe || v.way(f) > 0.6 || friend_at(dock.at, 12.0),
                Plan::Fight => safe || v.way(e) > 0.7,
                Plan::Cargo => safe && v.way(f) > 0.52 || v.way(e) > 0.7 || v.pods.is_empty(),
            }
        };
        self.block = blocked && want;
        if dock.who.is_none() && want {
            // Who is on his way already goes on.
            let best = free.iter().copied().min_by(|&a, &b| {
                let far = |id: u16| {
                    let on_it = self.job(id) == Some(Job::Dock);
                    let bias = if on_it { -15.0 } else { 0.0 };
                    let busy = if v.carrying(id) && !blocked {
                        15.0
                    } else {
                        0.0
                    };
                    place(id).distance(dock.at) + bias + busy
                };
                far(a).total_cmp(&far(b))
            });
            if let Some(id) = best {
                self.jobs.insert(id, Job::Dock);
                free.retain(|&x| x != id);
            }
        }
        free.retain(|&id| dock.who != Some(id));

        // Fighters. Who fetches a weapon already goes on, if he can.
        let mut wish: usize = match self.plan {
            Plan::Cargo => 1,
            Plan::Freighter => 1,
            Plan::Fight => 2,
        };
        if v.stock(e) >= 0.65 || v.way(e) > 0.7 {
            wish += 1;
        }
        if v.stock(f) >= 0.8 && !v.pods.is_empty() {
            wish = 1;
        }
        let here = |id: u16| place(id);
        let has = |id: u16, u: Upgrade| match u {
            Upgrade::Speed => v.speed.get(id as usize) == Some(&true),
            Upgrade::Shield => world.duty(id).is_some_and(|d| d.shield > 0),
            _ => false,
        };
        for id in std::mem::take(&mut free) {
            let going = match self.job(id) {
                Some(Job::Arm(u)) => !has(id, u) && v.station_with(f, u, here(id)).is_some(),
                _ => false,
            };
            if going && fighters < wish.max(1) {
                fighters += 1;
            } else {
                free.push(id);
            }
        }
        let mut left = v.pods.len();
        while fighters < wish && !free.is_empty() {
            // Who has a pod comes first, then who is nearest to a station.
            let mut best: Option<(f32, u16, Upgrade)> = None;
            for &id in &free {
                if !v.carrying(id) && left == 0 {
                    continue;
                }
                for u in [Upgrade::Laser, Upgrade::Mace, Upgrade::Sword] {
                    let Some((i, _)) = v.station_with(f, u, here(id)) else {
                        continue;
                    };
                    let far = here(id).distance(v.ground.stations[i].0);
                    let taste = (self.rng.next() % 20) as f32;
                    let empty = if v.carrying(id) { 0.0 } else { 25.0 };
                    let score = far + taste + empty;
                    if best.is_none_or(|b| score < b.0) {
                        best = Some((score, id, u));
                    }
                }
            }
            let Some((_, id, weapon)) = best else { break };
            // Speed or a shield first, now and then.
            let extra = [Upgrade::Speed, Upgrade::Shield]
                .into_iter()
                .find(|&u| !has(id, u) && v.station_with(f, u, here(id)).is_some() && left > 6);
            let job = match extra {
                Some(u) if self.dice(100) < 30 => u,
                _ => weapon,
            };
            self.jobs.insert(id, Job::Arm(job));
            left = left.saturating_sub(1);
            fighters += 1;
            free.retain(|&x| x != id);
        }
        for id in free {
            self.jobs.insert(id, Job::Haul);
        }
    }
}
