//! The session log: every build writes one (owner, 2026-12-08), so any
//! stall, freeze or crash can be investigated afterwards.
//!
//! Each run writes `logs/session-<date>_<time>.log` next to the game; the
//! newest [`KEEP_SESSIONS`] are kept, so restarting after a freeze never
//! loses the log of the run that froze. A file holds:
//! - a header: version, build, system, the settings in use;
//! - events: games started and left, chat (bots, commands, notices), kills,
//!   settings changes, errors;
//! - a heartbeat every 10 s: frame rate, slowest frame, tick, players,
//!   weapons, doors, bricks, route search work, memory;
//! - every stall of 100 ms or more, with the stage the game was in (a
//!   watchdog thread samples every 100 ms);
//! - a PANIC report (message, place, backtrace) whenever any part of the
//!   game fails; the game may carry on (a sound thread) or close.
//!
//! Every line is flushed at once: a forced close loses nothing written.
//! The watchdog only observes the game thread; it never changes game state.
use std::fmt::Display;
use std::io::Write;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Session logs kept in the `logs` folder (oldest removed first).
const KEEP_SESSIONS: usize = 20;
/// Log format version (raise it when lines change meaning).
const SCHEMA: u32 = 4;
const SAMPLE: Duration = Duration::from_millis(100);
const HEARTBEAT: Duration = Duration::from_secs(10);

/// A log this long goes on in a new file (and the oldest is removed): a zone
/// may run for months.
const LONGEST: u64 = 32 << 20;

struct Written {
    file: std::fs::File,
    name: String,
    bytes: u64,
}

static FILE: OnceLock<Mutex<Written>> = OnceLock::new();
static START: OnceLock<Instant> = OnceLock::new();
static SETTINGS: Mutex<Option<String>> = Mutex::new(None);

static TICK_STAGE: AtomicU64 = AtomicU64::new(0);
static COUNTS: AtomicU64 = AtomicU64::new(0);
static MAP_STATE: AtomicU64 = AtomicU64::new(0);
static FRAMES: AtomicU64 = AtomicU64::new(0);
static FRAME_US_SUM: AtomicU64 = AtomicU64::new(0);
static SLOW: AtomicU64 = AtomicU64::new(0);
static MAX_FRAME_US: AtomicU64 = AtomicU64::new(0);
static LAST_TICKS: AtomicU64 = AtomicU64::new(0);
static LAST_SIM_US: AtomicU64 = AtomicU64::new(0);

/// Write one line, stamped with the time since start and the clock.
fn line(text: impl Display) {
    let Some(file) = FILE.get() else {
        return; // tests and tools: no log
    };
    let elapsed = START.get().map_or(0, |s| s.elapsed().as_millis());
    let clock = chrono::Local::now().format("%H:%M:%S%.3f");
    if let Ok(mut f) = file.lock() {
        let l = format!("[{elapsed:>9} ms {clock}] {text}\n");
        if f.bytes > LONGEST {
            if let Some(new) = open_session_file(&f.name) {
                (f.file, f.bytes) = (new, 0);
            }
        }
        f.bytes += l.len() as u64;
        let _ = f.file.write_all(l.as_bytes());
        let _ = f.file.flush();
    }
}

/// The time on this computer, for people.
pub fn clock() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M").to_string()
}

/// Something that happened (a game started, a chat line, an error...).
pub fn event(text: impl Display) {
    line(format_args!("event {text}"));
}

/// The settings as saved: all of them the first time, then only the lines
/// that changed.
pub fn settings(text: &str) {
    let Ok(mut last) = SETTINGS.lock() else {
        return;
    };
    match last.as_deref() {
        None => {
            for l in text.lines().filter(|l| !l.trim().is_empty()) {
                line(format_args!("setting {l}"));
            }
        }
        Some(old) => {
            let old: std::collections::HashSet<&str> = old.lines().collect();
            for l in text.lines().filter(|l| !old.contains(l)) {
                line(format_args!("setting_changed {l}"));
            }
        }
    }
    *last = Some(text.to_owned());
}

pub fn tick_stage(stage: u64, tick: u64) {
    TICK_STAGE.store((tick << 3) | stage, Relaxed);
}

pub fn counts(players: usize, weapons: usize) {
    COUNTS.store(((players as u64) << 32) | weapons as u64, Relaxed);
}

/// Doors shut (bit per door type) and bricks on the map, for the heartbeat.
pub fn map_state(doors_closed: u8, bricks: usize) {
    MAP_STATE.store(((doors_closed as u64) << 32) | bricks as u64, Relaxed);
}

pub fn frame_sample(frame_us: u64, ticks: u32, sim_us: u64) {
    FRAMES.fetch_add(1, Relaxed);
    FRAME_US_SUM.fetch_add(frame_us, Relaxed);
    MAX_FRAME_US.fetch_max(frame_us, Relaxed);
    if frame_us >= 50_000 {
        SLOW.fetch_add(1, Relaxed);
    }
    LAST_TICKS.store(ticks as u64, Relaxed);
    LAST_SIM_US.store(sim_us, Relaxed);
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
    /// Begin this run's log, `logs/<name>-<date>_<time>.log`.
    pub fn new(name: &str) -> Self {
        START.get_or_init(Instant::now);
        let state = Arc::new(Mutex::new(State {
            stage: "startup",
            tick: 0,
            since: Instant::now(),
        }));
        if let Some(file) = open_session_file(name) {
            let _ = FILE.set(Mutex::new(Written {
                file,
                name: name.to_owned(),
                bytes: 0,
            }));
            header();
            install_panic_hook();
            let shared = Arc::clone(&state);
            let _ = std::thread::Builder::new()
                .name("freeze-watchdog".into())
                .spawn(move || watchdog(&shared));
        }
        Self { state }
    }

    /// The same for a program without a game: no stalls are looked for (its
    /// window may well be minimised for days).
    pub fn plain(name: &str) -> Self {
        START.get_or_init(Instant::now);
        if let Some(file) = open_session_file(name) {
            let _ = FILE.set(Mutex::new(Written {
                file,
                name: name.to_owned(),
                bytes: 0,
            }));
            header();
            install_panic_hook();
        }
        Self {
            state: Arc::new(Mutex::new(State {
                stage: "",
                tick: 0,
                since: Instant::now(),
            })),
        }
    }

    pub fn stage(&mut self, stage: &'static str, tick: u64) {
        if let Ok(mut s) = self.state.lock() {
            s.stage = stage;
            s.tick = tick;
            s.since = Instant::now();
        }
    }
}

impl Drop for Log {
    fn drop(&mut self) {
        event("session ended normally");
    }
}

/// A new file in `logs/`, after removing the oldest beyond the limit.
fn open_session_file(name: &str) -> Option<std::fs::File> {
    let dir = crate::bot_files::program_dir().join("logs");
    std::fs::create_dir_all(&dir).ok()?;
    let mut old: Vec<_> = std::fs::read_dir(&dir)
        .ok()?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with(&format!("{name}-")) && n.ends_with(".log"))
        })
        .collect();
    // Names hold the date and time, so name order is age order.
    old.sort();
    while old.len() >= KEEP_SESSIONS {
        let _ = std::fs::remove_file(old.remove(0));
    }
    let time = chrono::Local::now().format("%Y-%m-%d_%H-%M-%S");
    std::fs::File::create(dir.join(format!("{name}-{time}.log"))).ok()
}

fn header() {
    line(format_args!(
        "session_start schema={SCHEMA} version={} build={} os={} arch={} cpu_threads={} date={}",
        env!("CARGO_PKG_VERSION"),
        option_env!("GITHUB_SHA").map_or("local", |s| &s[..s.len().min(12)]),
        std::env::consts::OS,
        std::env::consts::ARCH,
        std::thread::available_parallelism().map_or(0, |n| n.get()),
        chrono::Local::now().format("%Y-%m-%d %H:%M:%S %:z"),
    ));
    let dev: Vec<String> = std::env::vars()
        .filter(|(k, _)| k.starts_with("SSR_"))
        .map(|(k, v)| format!("{k}={v}"))
        .collect();
    if !dev.is_empty() {
        line(format_args!("developer_options {}", dev.join(" ")));
    }
    if let Some(memory) = memory_mb() {
        line(format_args!("memory_at_start {memory}"));
    }
}

fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current();
        line(format_args!(
            "PANIC thread={} {info}\n{}",
            thread.name().unwrap_or("unnamed"),
            std::backtrace::Backtrace::force_capture()
        ));
        previous(info);
    }));
}

fn watchdog(shared: &Mutex<State>) {
    let mut last_heartbeat = Instant::now();
    loop {
        std::thread::sleep(SAMPLE);
        let (stage, tick, age) = {
            let Ok(s) = shared.lock() else { break };
            (s.stage, s.tick, s.since.elapsed())
        };
        let stalled = age >= SAMPLE;
        let heartbeat = last_heartbeat.elapsed() >= HEARTBEAT;
        if !stalled && !heartbeat {
            continue;
        }
        let kind = if stalled { "STALL" } else { "heartbeat" };
        line(format_args!(
            "{kind} tick={tick} stage={stage} stage_ms={}",
            age.as_millis()
        ));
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
        let map = MAP_STATE.load(Relaxed);
        let [calls, nodes, limits, us, max_us, active, active_nodes] = bots::perf::sample();
        let [bot, work, radius, longest_bot, longest_us] = bots::perf::work_sample();
        if heartbeat {
            let interval = last_heartbeat.elapsed().as_secs_f64();
            let frames = FRAMES.swap(0, Relaxed);
            let frame_us = FRAME_US_SUM.swap(0, Relaxed);
            line(format_args!(
                "  frames fps={:.1} avg_ms={:.2} max_ms={:.1} slow_50ms={} last_ticks={} last_sim_us={} memory={}",
                frames as f64 / interval,
                frame_us as f64 / frames.max(1) as f64 / 1000.0,
                MAX_FRAME_US.swap(0, Relaxed) as f64 / 1000.0,
                SLOW.swap(0, Relaxed),
                LAST_TICKS.load(Relaxed),
                LAST_SIM_US.load(Relaxed),
                memory_mb().unwrap_or_else(|| "unknown".into()),
            ));
            last_heartbeat = Instant::now();
        }
        line(format_args!(
            "  detail tick={} substage={substage} players={} weapons={} doors_closed={:#04x} bricks={} active_bot={bot} bot_work={work} radius={radius} longest_bot={longest_bot} longest_bot_us={longest_us}",
            detail >> 3,
            counts >> 32,
            counts & u32::MAX as u64,
            map >> 32,
            map & u32::MAX as u64,
        ));
        line(format_args!(
            "  paths calls={calls} nodes={nodes} limits={limits} total_us={us} max_us={max_us} active={active} active_nodes={active_nodes}"
        ));
    }
}

/// The game's memory use, as "<working set> MB in use, <private> MB
/// committed" where the system can tell.
fn memory_mb() -> Option<String> {
    memory::bytes().map(|(resident, committed)| {
        format!(
            "{}MB_in_use/{}MB_committed",
            resident / (1024 * 1024),
            committed / (1024 * 1024)
        )
    })
}

#[cfg(windows)]
mod memory {
    #[repr(C)]
    #[allow(non_snake_case)]
    struct ProcessMemoryCounters {
        cb: u32,
        PageFaultCount: u32,
        PeakWorkingSetSize: usize,
        WorkingSetSize: usize,
        QuotaPeakPagedPoolUsage: usize,
        QuotaPagedPoolUsage: usize,
        QuotaPeakNonPagedPoolUsage: usize,
        QuotaNonPagedPoolUsage: usize,
        PagefileUsage: usize,
        PeakPagefileUsage: usize,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcess() -> isize;
        fn K32GetProcessMemoryInfo(
            process: isize,
            counters: *mut ProcessMemoryCounters,
            cb: u32,
        ) -> i32;
    }

    pub fn bytes() -> Option<(u64, u64)> {
        let size = std::mem::size_of::<ProcessMemoryCounters>() as u32;
        // SAFETY: an all-zero counters struct is valid; the call writes at
        // most `size` bytes into it and reads nothing else.
        unsafe {
            let mut c: ProcessMemoryCounters = std::mem::zeroed();
            c.cb = size;
            (K32GetProcessMemoryInfo(GetCurrentProcess(), &mut c, size) != 0)
                .then_some((c.WorkingSetSize as u64, c.PagefileUsage as u64))
        }
    }
}

#[cfg(target_os = "linux")]
mod memory {
    pub fn bytes() -> Option<(u64, u64)> {
        let statm = std::fs::read_to_string("/proc/self/statm").ok()?;
        let mut f = statm.split_whitespace().map(|v| v.parse::<u64>().ok());
        let size = f.next()??;
        let resident = f.next()??;
        Some((resident * 4096, size * 4096))
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod memory {
    pub fn bytes() -> Option<(u64, u64)> {
        None
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn memory_is_readable_here() {
        if cfg!(any(windows, target_os = "linux")) {
            let (resident, committed) = super::memory::bytes().expect("memory");
            assert!(resident > 0 && committed > 0);
        }
    }
}
