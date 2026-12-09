//! `Drupal\Component\Datetime\TimeInterface` and `Time`.

use std::time::{SystemTime as StdSystemTime, UNIX_EPOCH};

/// `TimeInterface`: the request time and the current time.
pub trait TimeInterface {
    /// `getRequestTime()`: the start of the request (seconds).
    fn request_time(&self) -> i64;
    /// `getRequestMicroTime()`.
    fn request_micro_time(&self) -> f64;
    /// `getCurrentTime()`.
    fn current_time(&self) -> i64 {
        self.current_micro_time() as i64
    }
    /// `getCurrentMicroTime()`.
    fn current_micro_time(&self) -> f64;
}

/// `Time`: the request time is fixed when the value is made (PHP reads
/// `REQUEST_TIME_FLOAT` of the request), the current time is the clock.
#[derive(Debug, Clone, Copy)]
pub struct SystemTime {
    request: f64,
}

fn now() -> f64 {
    StdSystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}

impl SystemTime {
    /// A clock whose request time is now.
    pub fn new() -> Self {
        SystemTime { request: now() }
    }

    /// A clock with a given request time (seconds since the epoch).
    pub fn with_request_time(request: f64) -> Self {
        SystemTime { request }
    }
}

impl Default for SystemTime {
    fn default() -> Self {
        Self::new()
    }
}

impl TimeInterface for SystemTime {
    fn request_time(&self) -> i64 {
        self.request as i64
    }

    fn request_micro_time(&self) -> f64 {
        self.request
    }

    fn current_micro_time(&self) -> f64 {
        now()
    }
}
