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
