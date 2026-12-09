//! The time service (`datetime.time`, `Drupal\Component\Datetime\TimeInterface`).
//!
//! The request time is fixed when the request starts. With
//! `$settings['rupal_parity_clock']` (PHP module `rupal_parity`) or
//! `RUPAL_PARITY_CLOCK`, all times are fixed, so PHP Drupal and Rupal give the
//! same timestamps.

use std::time::{SystemTime, UNIX_EPOCH};

/// A source of time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Clock {
    /// The system clock.
    System,
    /// A fixed Unix timestamp in seconds.
    Fixed(i64),
}

impl Clock {
    /// Makes the clock from the settings value `parity_clock`.
    pub fn from_settings(parity_clock: Option<i64>) -> Self {
        parity_clock.map_or(Self::System, Self::Fixed)
    }

    /// Current time in seconds with fraction (`getCurrentMicroTime()`).
    pub fn now_micro(self) -> f64 {
        match self {
            Self::Fixed(t) => t as f64,
            Self::System => SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0.0, |d| d.as_secs_f64()),
        }
    }

    /// Current time in seconds (`getCurrentTime()`).
    pub fn now(self) -> i64 {
        match self {
            Self::Fixed(t) => t,
            Self::System => SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX)),
        }
    }
}

/// The time of one request (`TimeInterface`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RequestTime {
    clock: Clock,
    request_micro: f64,
}

impl RequestTime {
    /// Fixes the request time now.
    pub fn start(clock: Clock) -> Self {
        Self {
            clock,
            request_micro: clock.now_micro(),
        }
    }

    /// `getRequestTime()`.
    pub fn request_time(&self) -> i64 {
        self.request_micro.floor() as i64
    }

    /// `getRequestMicroTime()`.
    pub fn request_micro_time(&self) -> f64 {
        self.request_micro
    }

    /// `getCurrentTime()`.
    pub fn current_time(&self) -> i64 {
        self.clock.now()
    }

    /// `getCurrentMicroTime()`.
    pub fn current_micro_time(&self) -> f64 {
        self.clock.now_micro()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_clock_gives_fixed_times() {
        let t = RequestTime::start(Clock::from_settings(Some(1_767_225_600)));
        assert_eq!(t.request_time(), 1_767_225_600);
        assert_eq!(t.current_time(), 1_767_225_600);
        assert_eq!(t.current_micro_time(), 1_767_225_600.0);
    }

    #[test]
    fn system_clock_moves_forward() {
        let t = RequestTime::start(Clock::from_settings(None));
        assert!(t.request_time() > 1_700_000_000);
        assert!(t.current_micro_time() >= t.request_micro_time());
    }
}
