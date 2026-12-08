//! Experimental simulation ownership boundary for the opt-in live client.
//! The worker never waits for the renderer, and the renderer never waits for
//! a simulation tick. Commands are bounded and snapshots replace older ones.
#![allow(dead_code)] // Removed when the client migrates to this interface.

use crate::game::Game;
use sim::ship::Input;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender, TrySendError};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const TICK: Duration = Duration::from_millis(10);
const EVENT_QUEUE: usize = 256;

/// One tick's transient output, separate from replaceable snapshots.
pub struct Events {
    pub tick: u64,
    pub world: Vec<sim::world::Event>,
    pub mode: Vec<modes::Out>,
    pub bounce: bool,
    pub replies: Vec<(String, bots::brain::Reply)>,
    pub notices: Vec<String>,
}

impl Events {
    fn take(game: &mut Game) -> Self {
        Self {
            tick: game.tick,
            world: std::mem::take(&mut game.events),
            mode: std::mem::take(&mut game.mode_out),
            bounce: std::mem::take(&mut game.bounce_sound),
            replies: std::mem::take(&mut game.bot_replies),
            notices: std::mem::take(&mut game.bot_notices),
        }
    }

    fn is_empty(&self) -> bool {
        self.world.is_empty()
            && self.mode.is_empty()
            && !self.bounce
            && self.replies.is_empty()
            && self.notices.is_empty()
    }
}

#[derive(Clone)]
pub struct Snapshot {
    pub tick: u64,
    pub me: u16,
    pub world: sim::world::World,
    pub lineup: bots::lineup::Lineup,
    pub bot_note: Option<String>,
    pub mode: modes::Runner,
    pub cfg: sim::cfg::Cfg,
    pub spawn_override: Option<[sim::settings::SpawnArea; 4]>,
}

impl Snapshot {
    /// Update only simulation-owned fields. Camera and transient presentation
    /// events stay with the client.
    pub fn apply_to(&self, view: &mut Game) {
        view.world = self.world.clone();
        view.tick = self.tick;
        view.me = self.me;
        view.bots.lineup = self.lineup.clone();
        view.bots.note = self.bot_note.clone();
        view.mode = self.mode.clone();
        view.cfg = self.cfg.clone();
        view.spawn_override = self.spawn_override;
    }

    fn capture(game: &Game) -> Self {
        Self {
            tick: game.tick,
            me: game.me,
            world: game.world.clone(),
            lineup: game.bots.lineup.clone(),
            bot_note: game.bots.note.clone(),
            mode: game.mode.clone(),
            cfg: game.cfg.clone(),
            spawn_override: game.spawn_override,
        }
    }
}

enum Command {
    Pressed(Input),
    Action(Box<dyn FnOnce(&mut Game) + Send>),
}

pub struct Worker {
    commands: SyncSender<Command>,
    held_input: Arc<Mutex<Input>>,
    snapshot: Arc<Mutex<Arc<Snapshot>>>,
    events: Receiver<Events>,
    overflow: Arc<AtomicU64>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Worker {
    pub fn spawn(game: Game) -> std::io::Result<Self> {
        let (commands, rx) = sync_channel(64);
        let (event_tx, events) = sync_channel(EVENT_QUEUE);
        let overflow = Arc::new(AtomicU64::new(0));
        let dropped = Arc::clone(&overflow);
        let snapshot = Arc::new(Mutex::new(Arc::new(Snapshot::capture(&game))));
        let stop = Arc::new(AtomicBool::new(false));
        let output = Arc::clone(&snapshot);
        let stopping = Arc::clone(&stop);
        let held_input = Arc::new(Mutex::new(Input::NONE));
        let worker_input = Arc::clone(&held_input);
        let thread = thread::Builder::new()
            .name("simulation-100hz".into())
            .spawn(move || {
                run(
                    game,
                    rx,
                    &worker_input,
                    &output,
                    &stopping,
                    event_tx,
                    &dropped,
                )
            })?;
        Ok(Self {
            commands,
            held_input,
            snapshot,
            events,
            overflow,
            stop,
            thread: Some(thread),
        })
    }

    /// False means the caller must retry; a pressed input is never silently
    /// discarded by this API.
    pub fn held(&self, input: Input) -> bool {
        if let Ok(mut held) = self.held_input.try_lock() {
            *held = input;
            true
        } else {
            false
        }
    }

    pub fn pressed(&self, input: Input) -> bool {
        self.send(Command::Pressed(input))
    }

    pub fn action(&self, action: impl FnOnce(&mut Game) + Send + 'static) -> bool {
        self.send(Command::Action(Box::new(action)))
    }

    fn send(&self, command: Command) -> bool {
        match self.commands.try_send(command) {
            Ok(()) => true,
            Err(TrySendError::Full(_) | TrySendError::Disconnected(_)) => false,
        }
    }

    /// Use the previous snapshot if publication happens concurrently.
    pub fn latest(&self) -> Option<Arc<Snapshot>> {
        self.snapshot.try_lock().ok().map(|s| Arc::clone(&s))
    }

    /// Drain bounded event batches in tick order; never wait for a tick.
    pub fn drain_events(&self) -> Vec<Events> {
        self.events.try_iter().take(EVENT_QUEUE).collect()
    }

    /// Overflow is explicit rather than silently replaying stale events or
    /// allowing an unresponsive renderer to block physics.
    pub fn lost_event_batches(&self) -> u64 {
        self.overflow.load(Ordering::Relaxed)
    }

    pub fn is_finished(&self) -> bool {
        self.thread.as_ref().is_none_or(JoinHandle::is_finished)
    }

    pub fn request_stop(&self) {
        self.stop.store(true, Ordering::Release);
        if let Some(worker) = &self.thread {
            worker.thread().unpark();
        }
    }

    /// Only reap a completed worker; never block the render thread.
    pub fn reap(&mut self) -> bool {
        if self.thread.as_ref().is_some_and(JoinHandle::is_finished) {
            let worker = self.thread.take().expect("finished worker exists");
            let _ = worker.join();
        }
        self.thread.is_none()
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.request_stop();
    }
}

fn run(
    mut game: Game,
    commands: Receiver<Command>,
    held_input: &Mutex<Input>,
    output: &Mutex<Arc<Snapshot>>,
    stop: &AtomicBool,
    events: SyncSender<Events>,
    overflow: &AtomicU64,
) {
    let mut held = Input::NONE;
    let mut deadline = Instant::now() + TICK;
    while !stop.load(Ordering::Acquire) {
        let now = Instant::now();
        if now < deadline {
            thread::park_timeout(deadline - now);
            continue;
        }
        if let Ok(input) = held_input.try_lock() {
            held = *input;
        }
        // Bounded drain: a producer cannot starve the next tick.
        for _ in 0..64 {
            match commands.try_recv() {
                Ok(Command::Pressed(input)) => {
                    game.advance(0.0, Input::NONE, input);
                }
                Ok(Command::Action(action)) => action(&mut game),
                Err(_) => break,
            }
        }
        game.run_tick(held);
        publish_events(&mut game, &events, overflow);
        let snapshot = Arc::new(Snapshot::capture(&game));
        if let Ok(mut current) = output.try_lock() {
            *current = snapshot;
        }
        deadline += TICK;
        // Do not create an unbounded catch-up loop after a long stall.
        if Instant::now().saturating_duration_since(deadline) >= TICK {
            deadline = Instant::now() + TICK;
        }
    }
}

fn publish_events(game: &mut Game, events: &SyncSender<Events>, overflow: &AtomicU64) {
    let batch = Events::take(game);
    if !batch.is_empty() && events.try_send(batch).is_err() {
        overflow.fetch_add(1, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_are_drained_once_in_order_and_overflow_is_counted() {
        let mut game = Game::new(sim::map::TileMap::empty());
        let (tx, rx) = sync_channel(2);
        let overflow = AtomicU64::new(0);
        for tick in 10..13 {
            game.tick = tick;
            game.bounce_sound = true;
            publish_events(&mut game, &tx, &overflow);
            assert!(!game.bounce_sound);
        }
        assert_eq!(rx.try_recv().unwrap().tick, 10);
        assert_eq!(rx.try_recv().unwrap().tick, 11);
        assert!(rx.try_recv().is_err());
        assert_eq!(overflow.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn presentation_copy_tracks_authoritative_ticks_without_owning_brains() {
        let mut game = Game::new(sim::map::TileMap::empty());
        let mut view = game.presentation_copy();
        let before = view.tick;
        game.run_tick(Input::NONE);
        Snapshot::capture(&game).apply_to(&mut view);
        assert_eq!(view.tick, before + 1);
        assert_eq!(view.player().ship, game.player().ship);
        assert!(view.bots.brain(view.me).is_none());
    }

    #[test]
    fn snapshots_keep_independent_map_and_player_state() {
        let mut game = Game::new(sim::map::TileMap::empty());
        let before = Snapshot::capture(&game);
        game.world.map.set(20, 20, 1);
        game.player_mut().ship.x += 1000;
        let after = Snapshot::capture(&game);
        assert_eq!(before.world.map.get(20, 20), 0);
        assert_eq!(after.world.map.get(20, 20), 1);
        assert_ne!(
            before.world.players[0].ship.x,
            after.world.players[0].ship.x
        );
    }

    #[test]
    fn worker_advances_without_rendering_and_stops() {
        let game = Game::new(sim::map::TileMap::empty());
        let initial = game.tick;
        let mut worker = Worker::spawn(game).unwrap();
        let deadline = Instant::now() + Duration::from_secs(3);
        let mut advanced = false;
        while Instant::now() < deadline {
            if worker.latest().is_some_and(|s| s.tick >= initial + 3) {
                advanced = true;
                break;
            }
            thread::sleep(Duration::from_millis(5));
        }
        worker.request_stop();
        let deadline = Instant::now() + Duration::from_secs(3);
        while !worker.reap() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(5));
        }
        assert!(advanced);
        assert!(worker.reap());
    }
}
