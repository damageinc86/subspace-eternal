//! Low-overhead persistent heartbeat and stall detection. A watchdog only
//! observes the game thread; it never changes simulation state.
use std::io::Write;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

static SLOW: AtomicU64 = AtomicU64::new(0);
static MAX_FRAME_US: AtomicU64 = AtomicU64::new(0);
static LAST_TICKS: AtomicU64 = AtomicU64::new(0);
static LAST_SIM_US: AtomicU64 = AtomicU64::new(0);

pub fn frame_sample(frame_us: u64, ticks: u32, sim_us: u64) {
    MAX_FRAME_US.fetch_max(frame_us, Relaxed);
    if frame_us >= 50_000 {
        SLOW.fetch_add(1, Relaxed);
    }
    LAST_TICKS.store(ticks as u64, Relaxed);
    LAST_SIM_US.store(sim_us, Relaxed);
}
use std::time::{Duration, Instant};

static TICK_STAGE: AtomicU64 = AtomicU64::new(0);
static COUNTS: AtomicU64 = AtomicU64::new(0);

pub fn tick_stage(stage: u64, tick: u64) {
    TICK_STAGE.store((tick << 3) | stage, Relaxed);
}

pub fn counts(players: usize, weapons: usize) {
    COUNTS.store(((players as u64) << 32) | weapons as u64, Relaxed);
}

struct State {
    stage: &'static str,
    tick: u64,
    since: Instant,
}

pub struct Log {
    state: Arc<Mutex<State>>,
}

impl Log {
    pub fn new() -> Self {
        let state = Arc::new(Mutex::new(State {
            stage: "startup",
            tick: 0,
            since: Instant::now(),
        }));
        let shared = Arc::clone(&state);
        let path = crate::options::file_path().with_file_name("freeze-diagnostics.log");
        let _ = std::thread::Builder::new()
            .name("freeze-watchdog".into())
            .spawn(move || {
                let Ok(mut file) = std::fs::File::create(path) else {
                    return;
                };
                let start = Instant::now();
                let mut last_heartbeat = Instant::now();
                let _ = writeln!(file, "diagnostic_schema=3 version={}", env!("CARGO_PKG_VERSION"));
                let _ = file.flush();
                loop {
                    std::thread::sleep(Duration::from_millis(100));
                    let (stage, tick, age) = {
                        let Ok(s) = shared.lock() else { break };
                        (s.stage, s.tick, s.since.elapsed())
                    };
                    if age >= Duration::from_millis(100)
                        || last_heartbeat.elapsed() >= Duration::from_secs(10)
                    {
                        let _ = writeln!(
                            file,
                            "elapsed_ms={} tick={tick} stage={stage} stage_ms={}",
                            start.elapsed().as_millis(),
                            age.as_millis()
                        );
                        let detail = TICK_STAGE.load(Relaxed);
                        let substage = match detail & 7 {
                            1 => "bot_manage",
                            2 => "bot_inputs",
                            3 => "world_step",
                            4 => "mode",
                            5 => "events",
                            _ => "between_ticks",
                        };
                        let counts = COUNTS.load(Relaxed);
                        let [calls, nodes, limits, us, max_us, active, active_nodes] =
                            bots::perf::sample();
                        let [bot, work, radius, longest_bot, longest_us] = bots::perf::work_sample();
                        let _ = writeln!(
                            file,
                            "frame slow_50ms={} max_us={} last_ticks={} last_sim_us={} active_bot={bot} bot_work={work} radius={radius} longest_bot={longest_bot} longest_bot_us={longest_us}",
                            SLOW.swap(0, Relaxed),
                            MAX_FRAME_US.swap(0, Relaxed),
                            LAST_TICKS.load(Relaxed),
                            LAST_SIM_US.load(Relaxed),
                        );
                        let _ = writeln!(
                            file,
                            "detail tick={} substage={substage} players={} weapons={} path_calls={calls} path_nodes={nodes} path_limits={limits} path_total_us={us} path_max_us={max_us} path_active={active} path_active_nodes={active_nodes}",
                            detail >> 3,
                            counts >> 32,
                            counts & u32::MAX as u64,
                        );
                        let _ = file.flush();
                        last_heartbeat = Instant::now();
                    }
                }
            });
        Self { state }
    }

    pub fn stage(&mut self, stage: &'static str, tick: u64) {
        if let Ok(mut s) = self.state.lock() {
            s.stage = stage;
            s.tick = tick;
            s.since = Instant::now();
        }
    }
}
