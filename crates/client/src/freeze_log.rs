//! Low-overhead persistent heartbeat and stall detection. A watchdog only
//! observes the game thread; it never changes simulation state.
use std::io::Write;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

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
                loop {
                    std::thread::sleep(Duration::from_millis(250));
                    let (stage, tick, age) = {
                        let Ok(s) = shared.lock() else { break };
                        (s.stage, s.tick, s.since.elapsed())
                    };
                    if age >= Duration::from_millis(250)
                        || last_heartbeat.elapsed() >= Duration::from_secs(10)
                    {
                        let _ = writeln!(
                            file,
                            "elapsed_ms={} tick={tick} stage={stage} stage_ms={}",
                            start.elapsed().as_millis(),
                            age.as_millis()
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
