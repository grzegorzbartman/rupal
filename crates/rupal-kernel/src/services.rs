//! Core services that the kernel provides: `settings` (synthetic, set
//! from the kernel's [`Settings`]) and `datetime.time`.

use crate::context::RequestContext;
use crate::settings::Settings;
use crate::time::Clock;
use rupal_service::{declare_service, service};

declare_service! {
    /// `settings` (Drupal `Settings::getInstance()`). Synthetic: the kernel
    /// sets it in each snapshot from the settings it booted with.
    pub struct SettingsService: "settings" => Settings;
}

/// `Drupal\Component\Datetime\TimeInterface`.
pub trait TimeInterface: Send + Sync + std::fmt::Debug {
    /// `getRequestTime()`.
    fn request_time(&self) -> i64;
    /// `getRequestMicroTime()`.
    fn request_micro_time(&self) -> f64;
    /// `getCurrentTime()`.
    fn current_time(&self) -> i64;
    /// `getCurrentMicroTime()`.
    fn current_micro_time(&self) -> f64;
}

declare_service! {
    /// `datetime.time`
    pub struct TimeService: "datetime.time" => dyn TimeInterface;
}

/// `Drupal\Component\Datetime\Time`: the request time comes from the current
/// request ([`RequestContext`]), the current time from the system clock.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemTime;

impl TimeInterface for SystemTime {
    fn request_time(&self) -> i64 {
        RequestContext::with(|c| c.time.request_time()).unwrap_or_else(|| Clock::System.now())
    }

    fn request_micro_time(&self) -> f64 {
        RequestContext::with(|c| c.time.request_micro_time())
            .unwrap_or_else(|| Clock::System.now_micro())
    }

    fn current_time(&self) -> i64 {
        Clock::System.now()
    }

    fn current_micro_time(&self) -> f64 {
        Clock::System.now_micro()
    }
}

/// `datetime.time` in `core.services.yml`.
#[service(TimeService, module = "core")]
fn time() -> SystemTime {
    SystemTime
}
