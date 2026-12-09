//! The time service for long-lived services (`datetime.time` injected into
//! cache backends, key/value stores, flood, queue).
//!
//! PHP services read the time of the current request from the request stack.
//! Rupal services live across requests, so they read it per call:
//! [`ContextTime`] takes the request time of the current
//! [`RequestContext`](crate::RequestContext) and falls back to the time when
//! the service was made (like `REQUEST_TIME` of a PHP CLI script).
//! [`ManualTime`] is a settable time for tests and parity runs.

use crate::context::RequestContext;
use crate::services::TimeInterface;
use crate::time::{Clock, RequestTime};
use std::sync::atomic::{AtomicU64, Ordering};

/// The request time of the current [`RequestContext`]; outside a request the
/// time when this value was made. Current times come from the clock.
#[derive(Debug, Clone, Copy)]
pub struct ContextTime {
    clock: Clock,
    fallback: RequestTime,
}

impl ContextTime {
    /// A time service on `clock`.
    pub fn new(clock: Clock) -> Self {
        Self {
            clock,
            fallback: RequestTime::start(clock),
        }
    }
}

impl TimeInterface for ContextTime {
    fn request_time(&self) -> i64 {
        RequestContext::with(|c| c.time.request_time())
            .unwrap_or_else(|| self.fallback.request_time())
    }

    fn request_micro_time(&self) -> f64 {
        RequestContext::with(|c| c.time.request_micro_time())
            .unwrap_or_else(|| self.fallback.request_micro_time())
    }

    fn current_time(&self) -> i64 {
        self.clock.now()
    }

    fn current_micro_time(&self) -> f64 {
        self.clock.now_micro()
    }
}

/// A time that only changes when it is set. Request time and current time
/// are the same value.
#[derive(Debug)]
pub struct ManualTime {
    micro_bits: AtomicU64,
}

impl ManualTime {
    /// A time at `seconds`.
    pub fn new(seconds: i64) -> Self {
        Self {
            micro_bits: AtomicU64::new((seconds as f64).to_bits()),
        }
    }

    /// Sets the time in seconds.
    pub fn set(&self, seconds: i64) {
        self.set_micro(seconds as f64);
    }

    /// Sets the time in seconds with fraction.
    pub fn set_micro(&self, seconds: f64) {
        self.micro_bits.store(seconds.to_bits(), Ordering::SeqCst);
    }

    /// Moves the time forward by `seconds`.
    pub fn advance(&self, seconds: f64) {
        self.set_micro(self.current_micro_time() + seconds);
    }
}

impl TimeInterface for ManualTime {
    fn request_micro_time(&self) -> f64 {
        self.current_micro_time()
    }

    fn request_time(&self) -> i64 {
        self.current_micro_time().floor() as i64
    }

    fn current_time(&self) -> i64 {
        self.request_time()
    }

    fn current_micro_time(&self) -> f64 {
        f64::from_bits(self.micro_bits.load(Ordering::SeqCst))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manual_time_moves_when_set() {
        let t = ManualTime::new(100);
        assert_eq!(t.request_time(), 100);
        t.advance(1.5);
        assert_eq!(t.request_time(), 101);
        assert_eq!(t.current_micro_time(), 101.5);
    }

    #[test]
    fn context_time_falls_back_outside_a_request() {
        let t = ContextTime::new(Clock::Fixed(42));
        assert_eq!(t.request_time(), 42);
        assert_eq!(t.current_time(), 42);
    }
}
