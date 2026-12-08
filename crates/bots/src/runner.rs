//! Runs an arena's bots: brings them in and out as the lineup says, and
//! asks each one for its keys every tick.
//!
//! The runner is the only part that changes the `World`, and only as an
//! arena manager would: players enter, change ship and leave. Bots fly
//! through [`Brain::think`], which only reads the world.

use crate::brain::{Brain, MapCache};
use crate::lineup::{plan, Action, Lineup, State};
use crate::set::Freq;
use sim::ship::Input;
use sim::world::World;
use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::mpsc::{sync_channel, Receiver, SyncSender, TryRecvError, TrySendError};

const MAX_PENDING_CHAT: usize = 64;

struct PendingChat {
    sender: Option<u16>,
    sender_name: String,
    level: i32,
    chat: crate::zero::commands::ChatType,
    to: Option<u16>,
    text: String,
}

struct ThinkJob {
    world: World,
    brains: Vec<Option<Brain>>,
    cache: MapCache,
}

struct ThinkResult {
    brains: Vec<Option<Brain>>,
    cache: MapCache,
    inputs: Vec<(u16, Input)>,
    tick: u32,
}

const MAX_INPUT_AGE: u32 = 5;

/// Only continuous controls may be reused between completed decisions.
fn held_only(input: Input) -> Input {
    Input {
        forward: input.forward,
        backward: input.backward,
        left: input.left,
        right: input.right,
        afterburner: input.afterburner,
        bullet: input.bullet,
        bomb: input.bomb,
        mine: input.mine,
        ..Input::NONE
    }
}

// Each lane owns its own mutable path graph and search scratch. Brains
// stay assigned by player id so the expensive caches persist across jobs.
struct LaneJob {
    world: Arc<World>,
    brains: Vec<(u16, Brain)>,
}

struct LaneResult {
    brains: Vec<(u16, Brain)>,
    inputs: Vec<(u16, Input)>,
}

struct ThinkLane {
    jobs: SyncSender<LaneJob>,
    results: Receiver<LaneResult>,
}

impl ThinkLane {
    fn spawn(index: usize) -> std::io::Result<Self> {
        let (jobs, rx) = sync_channel::<LaneJob>(1);
        let (tx, results) = sync_channel(1);
        std::thread::Builder::new()
            .name(format!("bot-nav-{index}"))
            .spawn(move || {
                let mut cache = MapCache::new();
                while let Ok(mut job) = rx.recv() {
                    cache.searches = 0;
                    let mut inputs = Vec::with_capacity(job.brains.len());
                    for (id, brain) in &mut job.brains {
                        let _timer = crate::perf::BotTimer::new(*id);
                        inputs.push((*id, brain.think(&job.world, *id, &mut cache)));
                    }
                    if tx
                        .send(LaneResult {
                            brains: job.brains,
                            inputs,
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            })?;
        Ok(Self { jobs, results })
    }
}

fn think_parallel(
    lanes: &[ThinkLane],
    brains: &mut [Option<Brain>],
    world: World,
) -> Vec<(u16, Input)> {
    let world = Arc::new(world);
    let mut groups: Vec<Vec<(u16, Brain)>> = (0..lanes.len()).map(|_| Vec::new()).collect();
    for (id, brain) in brains.iter_mut().enumerate() {
        if let Some(brain) = brain.take() {
            groups[id % lanes.len()].push((id as u16, brain));
        }
    }
    let mut inputs = Vec::new();
    let mut sent = Vec::new();
    for (lane, group) in lanes.iter().zip(groups) {
        if group.is_empty() {
            continue;
        }
        let job = LaneJob {
            world: Arc::clone(&world),
            brains: group,
        };
        match lane.jobs.send(job) {
            Ok(()) => sent.push(lane),
            Err(error) => {
                // Recover ownership if a lane exited before receiving its job.
                for (id, brain) in error.0.brains {
                    brains[id as usize] = Some(brain);
                }
            }
        }
    }
    // Only the background coordinator waits. Neither physics nor rendering
    // waits for these lanes; there is one in-flight batch per coordinator.
    for lane in sent {
        if let Ok(result) = lane.results.recv() {
            for (id, brain) in result.brains {
                brains[id as usize] = Some(brain);
            }
            inputs.extend(result.inputs);
        }
    }
    inputs.sort_unstable_by_key(|(id, _)| *id);
    inputs
}

struct ThinkWorker {
    jobs: SyncSender<ThinkJob>,
    results: Receiver<ThinkResult>,
    busy: bool,
    held: Vec<(u16, Input)>,
    input_tick: u32,
}

impl ThinkWorker {
    fn spawn() -> std::io::Result<Self> {
        let count = std::thread::available_parallelism()
            .map_or(1, |n| n.get().saturating_sub(2).clamp(1, 4));
        let lanes = (0..count)
            .map(ThinkLane::spawn)
            .collect::<std::io::Result<Vec<_>>>()?;
        let (jobs, rx) = sync_channel::<ThinkJob>(1);
        let (tx, results) = sync_channel(1);
        std::thread::Builder::new()
            .name("bot-think".into())
            .spawn(move || {
                while let Ok(mut job) = rx.recv() {
                    let tick = job.world.tick;
                    let inputs = think_parallel(&lanes, &mut job.brains, job.world);
                    if tx
                        .send(ThinkResult {
                            brains: job.brains,
                            cache: job.cache,
                            inputs,
                            tick,
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            })?;
        Ok(Self {
            jobs,
            results,
            busy: false,
            held: Vec::new(),
            input_tick: 0,
        })
    }
}

fn think(brains: &mut [Option<Brain>], cache: &mut MapCache, world: &World) -> Vec<(u16, Input)> {
    let mut out = Vec::new();
    for (id, brain) in brains.iter_mut().enumerate() {
        if let Some(b) = brain {
            let _timer = crate::perf::BotTimer::new(id as u16);
            out.push((id as u16, b.think(world, id as u16, cache)));
        }
    }
    out
}

/// An arena's bots at work.
pub struct Runner {
    pub lineup: Lineup,
    /// Brains by player id.
    brains: Vec<Option<Brain>>,
    cache: MapCache,
    worker: Option<ThinkWorker>,
    pending_chat: VecDeque<PendingChat>,
    chat_overflow: u64,
    last_entry_tick: u32,
    seed: i32,
    /// Why the lineup's wish can't be met right now (for Zone Admin).
    pub note: Option<String>,
    /// The arena's name and the zone owner's, for zero's `!info` and
    /// `!help`.
    pub arena_name: String,
    pub owner: String,
}

impl Runner {
    pub fn new(seed: i32) -> Self {
        Self {
            lineup: Lineup::default(),
            brains: Vec::new(),
            cache: MapCache::new(),
            worker: None,
            pending_chat: VecDeque::new(),
            chat_overflow: 0,
            last_entry_tick: 0,
            seed,
            note: None,
            arena_name: String::new(),
            owner: String::new(),
        }
    }

    /// Opt-in experiment: one persistent worker, at most one outstanding job.
    pub fn enable_threaded_thinking(&mut self) -> std::io::Result<()> {
        if self.worker.is_none() {
            self.worker = Some(ThinkWorker::spawn()?);
        }
        Ok(())
    }

    /// Reclaim exclusive brain ownership before arena management.
    pub fn poll_thinking(&mut self, tick: u32) -> Option<Vec<(u16, Input)>> {
        let worker = self.worker.as_mut()?;
        if !worker.busy {
            return None;
        }
        match worker.results.try_recv() {
            Ok(result) => {
                worker.busy = false;
                self.brains = result.brains;
                self.cache = result.cache;
                // Never apply commands computed for a substantially older world.
                worker.input_tick = result.tick;
                worker.held.clear();
                Some(if tick.wrapping_sub(result.tick) <= MAX_INPUT_AGE {
                    worker.held = result
                        .inputs
                        .iter()
                        .map(|&(id, input)| (id, held_only(input)))
                        .collect();
                    result.inputs
                } else {
                    Vec::new()
                })
            }
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                self.worker = None;
                None
            }
        }
    }

    pub fn thinking(&self) -> bool {
        self.worker.as_ref().is_some_and(|w| w.busy)
    }

    fn brain_mut(&mut self, id: u16) -> &mut Option<Brain> {
        let i = id as usize;
        if self.brains.len() <= i {
            self.brains.resize_with(i + 1, || None);
        }
        &mut self.brains[i]
    }

    /// A bot leaves: its player goes, everyone forgets it.
    fn leave(&mut self, world: &mut World, id: u16) {
        world.remove_player(id);
        *self.brain_mut(id) = None;
        for b in self.brains.iter_mut().flatten() {
            b.bb.forget(id);
        }
    }

    /// Bring the arena in line with the lineup. Call once per tick, before
    /// [`Runner::inputs`]. `humans` are the people's player ids.
    pub fn manage(&mut self, world: &mut World, humans: &[u16]) {
        self.cache.searches = 0;
        let tick = world.tick;

        // Players we run whose lineup entry is gone (a new set was loaded).
        let ours: Vec<u16> = (0..self.brains.len() as u16)
            .filter(|&id| self.brains[id as usize].is_some())
            .collect();
        for id in ours {
            if self.lineup.bot_of(id).is_none() {
                self.leave(world, id);
            }
        }

        // What zero bots asked of the arena: a ship, a frequency, to leave.
        for i in 0..self.lineup.bots.len() {
            let State::InPlay { id, .. } = self.lineup.bots[i].state else {
                continue;
            };
            let Some(z) = self
                .brains
                .get_mut(id as usize)
                .and_then(|b| b.as_mut())
                .and_then(|b| b.zero.as_mut())
            else {
                continue;
            };
            let ship = z.bot.requested_ship.take();
            let freq = z.bot.requested_freq.take();
            let quit = std::mem::take(&mut z.quit);
            if quit {
                self.lineup.bots[i].held = true;
                continue;
            }
            // zero's ship request: 0-8 a ship (8 the Nightwasp), 9
            // spectating (owner, 2026-12-03).
            if ship == Some(crate::zero::behavior::SPECTATOR) {
                world.spectate(id, true);
            } else if let Some(s) =
                ship.and_then(|s| sim::settings::ShipKind::ALL.get(s as usize).copied())
            {
                if world.players[id as usize].spectating {
                    world.spectate(id, false);
                    // Back on the frequency its menu gives it (owner: the
                    // menu wins), not ASSS's emptiest team.
                    if let State::InPlay { freq, .. } = self.lineup.bots[i].state {
                        world.players[id as usize].frequency = freq;
                    }
                }
                self.lineup.bots[i].spec.ship = s;
            }
            if let Some(f) = freq {
                if world.players[id as usize].frequency != f {
                    world.change_frequency(id, f);
                }
                if let State::InPlay { freq, .. } = &mut self.lineup.bots[i].state {
                    *freq = f;
                }
                if matches!(self.lineup.bots[i].spec.freq, Freq::Fixed(_)) {
                    self.lineup.bots[i].spec.freq = Freq::Fixed(f);
                }
            }
        }

        // Changes to bots in play.
        for i in 0..self.lineup.bots.len() {
            let State::InPlay { id, freq, .. } = self.lineup.bots[i].state else {
                continue;
            };
            let spec = self.lineup.bots[i].spec.clone();
            if matches!(spec.freq, Freq::Fixed(f) if f != freq) {
                self.leave(world, id);
                self.lineup.left(i);
                continue;
            }
            if world.players[id as usize].kind != spec.ship {
                world.change_ship(id, spec.ship);
            }
            let seed = self.seed ^ ((id as i32) << 16) ^ tick as i32;
            let brain = self.brain_mut(id);
            if brain
                .as_ref()
                .is_none_or(|b| b.skill != spec.skill || b.behaviour != Some(spec.behaviour))
            {
                *brain = Some(Brain::new(spec.behaviour, spec.skill, seed));
            }
        }

        let human_freqs: Vec<u16> = humans
            .iter()
            .filter_map(|&h| world.players.get(h as usize))
            .map(|p| p.frequency)
            .collect();
        let max =
            (world.arena.flags.max_per_team > 0).then_some(world.arena.flags.max_per_team as u16);
        let (actions, note) = plan(&self.lineup, &human_freqs, max, tick, self.last_entry_tick);
        self.note = note;
        for a in actions {
            match a {
                Action::Leave { bot } => {
                    if let State::InPlay { id, .. } = self.lineup.bots[bot].state {
                        self.leave(world, id);
                    }
                    self.lineup.left(bot);
                }
                Action::Enter { bot, freq } => {
                    let spec = self.lineup.bots[bot].spec.clone();
                    let id = world.add_player(spec.ship, freq);
                    for b in self.brains.iter_mut().flatten() {
                        b.bb.forget(id);
                    }
                    let seed = self.seed ^ ((id as i32) << 16) ^ tick as i32;
                    *self.brain_mut(id) = Some(Brain::new(spec.behaviour, spec.skill, seed));
                    self.lineup.entered(bot, id, freq, tick);
                    self.last_entry_tick = tick.max(1);
                }
            }
        }
    }

    /// Every bot's keys for this tick, by player id.
    pub fn inputs(&mut self, world: &World) -> Vec<(u16, Input)> {
        if let Some(worker) = &mut self.worker {
            if !worker.busy {
                let job = ThinkJob {
                    world: world.clone(),
                    brains: std::mem::take(&mut self.brains),
                    cache: std::mem::take(&mut self.cache),
                };
                match worker.jobs.try_send(job) {
                    Ok(()) => worker.busy = true,
                    Err(TrySendError::Full(job) | TrySendError::Disconnected(job)) => {
                        self.brains = job.brains;
                        self.cache = job.cache;
                    }
                }
            }
            return if world.tick.wrapping_sub(worker.input_tick) <= MAX_INPUT_AGE {
                worker.held.clone()
            } else {
                Vec::new()
            };
        }
        think(&mut self.brains, &mut self.cache, world)
    }

    /// Drain deferred chat only after the worker has returned the brains.
    pub fn drain_chat(&mut self, world: &World) -> Vec<(u16, crate::brain::Reply)> {
        if self.thinking() {
            return Vec::new();
        }
        let mut replies = Vec::new();
        while let Some(message) = self.pending_chat.pop_front() {
            replies.extend(self.hear(
                world,
                message.sender,
                &message.sender_name,
                message.level,
                message.chat,
                message.to,
                &message.text,
            ));
        }
        replies
    }

    pub fn take_chat_overflow(&mut self) -> u64 {
        std::mem::take(&mut self.chat_overflow)
    }

    /// A chat line `sender` (named `sender_name`, of security `level`)
    /// typed: zero bots that hear it answer commands (`!behavior` ...).
    /// Private lines go to bot `to`; public lines to every bot; team lines
    /// to the sender's teammates. Returns (bot id, reply) pairs.
    #[allow(clippy::too_many_arguments)]
    pub fn hear(
        &mut self,
        world: &World,
        sender: Option<u16>,
        sender_name: &str,
        level: i32,
        chat: crate::zero::commands::ChatType,
        to: Option<u16>,
        text: &str,
    ) -> Vec<(u16, crate::brain::Reply)> {
        if self.thinking() {
            if self.pending_chat.len() < MAX_PENDING_CHAT {
                self.pending_chat.push_back(PendingChat {
                    sender,
                    sender_name: sender_name.to_owned(),
                    level,
                    chat,
                    to,
                    text: text.to_owned(),
                });
            } else {
                self.chat_overflow += 1;
            }
            return Vec::new();
        }
        use crate::zero::commands::ChatType;
        let mut out = Vec::new();
        let sender_freq = sender
            .and_then(|s| world.players.get(s as usize))
            .map(|p| p.frequency);
        for id in 0..self.brains.len() as u16 {
            if Some(id) == sender {
                continue;
            }
            let hears = match chat {
                ChatType::Private | ChatType::RemotePrivate => to == Some(id),
                ChatType::Team => {
                    sender_freq.is_some_and(|f| world.players[id as usize].frequency == f)
                }
                _ => true,
            };
            if !hears {
                continue;
            }
            let Some(Brain {
                zero: Some(z), rng, ..
            }) = self.brains[id as usize].as_mut()
            else {
                continue;
            };
            let o = z.hear(
                world,
                id,
                &mut self.cache,
                rng,
                &self.arena_name,
                &self.owner,
                sender_name,
                level,
                chat,
                text,
            );
            z.quit |= o.quit;
            out.extend(o.replies.into_iter().map(|r| (id, r)));
        }
        out
    }

    /// The name of the bot playing as player `id`.
    /// The brain driving player `id`, if a bot (for diagnostics).
    pub fn brain(&self, id: u16) -> Option<&Brain> {
        self.brains.get(id as usize).and_then(|b| b.as_ref())
    }

    pub fn name_of(&self, id: u16) -> Option<&str> {
        self.lineup
            .bot_of(id)
            .map(|i| self.lineup.bots[i].spec.name.as_str())
    }

    /// Every bot out now, and held until deployed again.
    pub fn recall_all(&mut self, world: &mut World) {
        self.lineup.deploy_all = false;
        self.lineup.dispersal.keep = None;
        for i in 0..self.lineup.bots.len() {
            self.lineup.bots[i].held = true;
            if let State::InPlay { id, .. } = self.lineup.bots[i].state {
                self.leave(world, id);
                self.lineup.left(i);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lineup::BringIn;
    use crate::set::builtin_sets;
    use sim::map::TileMap;
    use sim::settings::ShipKind;
    use sim::ship::Input;
    use sim::world::World;

    fn arena() -> (World, u16) {
        let mut w = World::new(TileMap::empty());
        let me = w.add_player(ShipKind::Warbird, 0);
        w.step(&[Input::NONE]);
        (w, me)
    }

    fn deployed(n_set: usize) -> (World, u16, Runner) {
        let (mut w, me) = arena();
        let mut r = Runner::new(42);
        r.lineup.load(&builtin_sets()[n_set]);
        r.lineup.dispersal.bring_in = BringIn::AllAtOnce;
        r.lineup.deploy_all = true;
        r.manage(&mut w, &[me]);
        (w, me, r)
    }

    #[test]
    fn held_controls_never_repeat_one_time_actions() {
        let input = Input {
            forward: true,
            bullet: true,
            repel: true,
            warp: true,
            multifire: true,
            attach: Some(2),
            detach_turrets: true,
            ..Input::NONE
        };
        assert_eq!(
            held_only(input),
            Input {
                forward: true,
                bullet: true,
                ..Input::NONE
            }
        );
    }

    #[test]
    fn deploy_adds_players_with_names() {
        let (w, me, r) = deployed(0);
        assert_eq!(w.players.len(), 9);
        assert_eq!(r.name_of(me), None);
        let names: Vec<&str> = (1..9).map(|id| r.name_of(id).unwrap()).collect();
        assert_eq!(
            names,
            ["Raptor", "Viper", "Hornet", "Ghost", "Brick", "Sting", "Moth", "Lance"]
        );
        assert_eq!(w.players[1].kind, ShipKind::Warbird);
        assert_eq!(w.players[1].frequency, 1);
    }

    #[test]
    fn recall_removes_players_and_keeps_human_id() {
        let (mut w, me, mut r) = deployed(0);
        r.recall_all(&mut w);
        assert!(w.players[1..].iter().all(|p| p.left));
        assert!(!w.players[me as usize].left);
        assert_eq!(r.lineup.in_play(), 0);
        r.manage(&mut w, &[me]);
        assert!(w.players[1..].iter().all(|p| p.left), "held bots stay out");
    }

    #[test]
    fn ship_change_in_play_calls_change_ship() {
        let (mut w, me, mut r) = deployed(1);
        let id = 1;
        assert_eq!(w.players[id].kind, ShipKind::Warbird);
        r.lineup.bots[0].spec.ship = ShipKind::Shark;
        r.manage(&mut w, &[me]);
        assert_eq!(w.players[id].kind, ShipKind::Shark);
    }

    #[test]
    fn inputs_only_for_in_play_bots() {
        let (mut w, me, mut r) = deployed(0);
        w.step(&vec![Input::NONE; w.players.len()]); // bots appear
        r.lineup.bots[0].held = true;
        r.manage(&mut w, &[me]);
        let ids: Vec<u16> = r.inputs(&w).into_iter().map(|(id, _)| id).collect();
        assert_eq!(ids, [2, 3, 4, 5, 6, 7, 8]);
    }

    #[test]
    fn load_replaces_players() {
        let (mut w, me, mut r) = deployed(0);
        r.lineup.load(&builtin_sets()[1]);
        r.lineup.deploy_all = true;
        r.manage(&mut w, &[me]);
        let alive: Vec<usize> = (1..w.players.len())
            .filter(|&i| !w.players[i].left)
            .collect();
        assert_eq!(alive.len(), 1);
        assert_eq!(r.name_of(alive[0] as u16), Some("Duelist"));
    }

    #[test]
    fn freq_change_moves_bot_to_new_team() {
        let (mut w, me, mut r) = deployed(1);
        r.lineup.bots[0].spec.freq = crate::set::Freq::Fixed(7);
        r.manage(&mut w, &[me]); // leaves
        r.manage(&mut w, &[me]); // comes back
        let id = (1..w.players.len()).find(|&i| !w.players[i].left).unwrap();
        assert_eq!(w.players[id].frequency, 7);
    }
}
