//! Time source. The limiter and the client never read the system clock directly.

use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub trait Clock: Send + Sync {
    /// Milliseconds since the Unix epoch.
    fn now_ms(&self) -> u64;
    fn sleep_ms(&self, ms: u64);
}

/// The real clock.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now_ms(&self) -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0)
    }

    fn sleep_ms(&self, ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }
}

/// A clock that only moves when told to; sleeping advances it.
#[derive(Clone, Debug, Default)]
pub struct FakeClock {
    now: Arc<Mutex<u64>>,
    slept: Arc<Mutex<u64>>,
}

impl FakeClock {
    pub fn new(start_ms: u64) -> FakeClock {
        FakeClock {
            now: Arc::new(Mutex::new(start_ms)),
            slept: Arc::new(Mutex::new(0)),
        }
    }

    pub fn advance(&self, ms: u64) {
        *self.now.lock().unwrap_or_else(|e| e.into_inner()) += ms;
    }

    pub fn set(&self, ms: u64) {
        *self.now.lock().unwrap_or_else(|e| e.into_inner()) = ms;
    }

    /// Total time spent in `sleep_ms`.
    pub fn slept_ms(&self) -> u64 {
        *self.slept.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl Clock for FakeClock {
    fn now_ms(&self) -> u64 {
        *self.now.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn sleep_ms(&self, ms: u64) {
        self.advance(ms);
        *self.slept.lock().unwrap_or_else(|e| e.into_inner()) += ms;
    }
}
