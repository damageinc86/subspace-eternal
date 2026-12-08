//! Relaxed atomic counters observed by the investigation watchdog.
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::Instant;

static CALLS: AtomicU64 = AtomicU64::new(0);
static NODES: AtomicU64 = AtomicU64::new(0);
static LIMITS: AtomicU64 = AtomicU64::new(0);
static MICROS: AtomicU64 = AtomicU64::new(0);
static MAX_MICROS: AtomicU64 = AtomicU64::new(0);
static ACTIVE_NODES: AtomicU64 = AtomicU64::new(0);
static ACTIVE: AtomicU64 = AtomicU64::new(0);

pub struct SearchTimer {
    start: Instant,
    nodes: u64,
}

impl SearchTimer {
    pub fn new() -> Self {
        ACTIVE_NODES.store(0, Relaxed);
        ACTIVE.fetch_add(1, Relaxed);
        Self {
            start: Instant::now(),
            nodes: 0,
        }
    }

    pub fn expanded(&mut self, nodes: usize) {
        self.nodes = nodes as u64;
        if nodes.is_multiple_of(1024) {
            ACTIVE_NODES.store(self.nodes, Relaxed);
        }
    }

    pub fn limited(&self) {
        LIMITS.fetch_add(1, Relaxed);
    }
}

impl Default for SearchTimer {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for SearchTimer {
    fn drop(&mut self) {
        let us = self.start.elapsed().as_micros() as u64;
        CALLS.fetch_add(1, Relaxed);
        NODES.fetch_add(self.nodes, Relaxed);
        MICROS.fetch_add(us, Relaxed);
        MAX_MICROS.fetch_max(us, Relaxed);
        ACTIVE.fetch_sub(1, Relaxed);
    }
}

/// Completed work since the previous sample, plus current search progress.
pub fn sample() -> [u64; 7] {
    [
        CALLS.swap(0, Relaxed),
        NODES.swap(0, Relaxed),
        LIMITS.swap(0, Relaxed),
        MICROS.swap(0, Relaxed),
        MAX_MICROS.swap(0, Relaxed),
        ACTIVE.load(Relaxed),
        ACTIVE_NODES.load(Relaxed),
    ]
}

static BOT: AtomicU64 = AtomicU64::new(0);
static WORK: AtomicU64 = AtomicU64::new(0);
static RADIUS: AtomicU64 = AtomicU64::new(0);
static LONGEST_BOT: AtomicU64 = AtomicU64::new(0);

// Upper 48 bits are duration, lower 16 bits are player id.
pub struct BotTimer {
    id: u16,
    start: Instant,
}

impl BotTimer {
    pub fn new(id: u16) -> Self {
        BOT.store(id as u64 + 1, Relaxed);
        Self {
            id,
            start: Instant::now(),
        }
    }
}

impl Drop for BotTimer {
    fn drop(&mut self) {
        let us = (self.start.elapsed().as_micros() as u64).min(u64::MAX >> 16);
        LONGEST_BOT.fetch_max((us << 16) | self.id as u64, Relaxed);
        BOT.store(0, Relaxed);
    }
}

/// Identifies expensive cache construction separately from route searches.
pub struct WorkTimer;

impl WorkTimer {
    pub fn new(work: u64, radius: i64) -> Self {
        RADIUS.store(radius as u64, Relaxed);
        WORK.store(work, Relaxed);
        Self
    }
}

impl Drop for WorkTimer {
    fn drop(&mut self) {
        WORK.store(0, Relaxed);
    }
}

pub fn work_sample() -> [u64; 5] {
    let longest = LONGEST_BOT.swap(0, Relaxed);
    [
        BOT.load(Relaxed),
        WORK.load(Relaxed),
        RADIUS.load(Relaxed),
        longest & 0xffff,
        longest >> 16,
    ]
}
