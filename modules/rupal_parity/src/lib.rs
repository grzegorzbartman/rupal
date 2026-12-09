//! Rupal port of the test module `rupal_parity`
//! (`reference/modules/rupal_parity`, PHP).
//!
//! `rupal_parity.services.yml`:
//!
//! ```yaml
//! rupal_parity.time:
//!   class: Drupal\rupal_parity\FixedTime
//!   decorates: datetime.time
//!   arguments: ['@rupal_parity.time.inner']
//! ```
//!
//! [`FixedTime`] returns `$settings['rupal_parity_clock']` for all four
//! times when it is set, and the inner service's times otherwise. The PHP
//! class reads `Settings::get()` on each call; Rupal reads the `settings`
//! service when the decorator is made, which is the same for one snapshot.

use rupal_kernel::{SettingsService, TimeInterface, TimeService};
use rupal_service::{Inject, service};
use std::fmt;
use std::sync::Arc;

rupal_hook::module!("rupal_parity");

/// The module's info (`reference/modules/rupal_parity/rupal_parity.info.yml`
/// of the PHP reference site, where it is `modules/custom/rupal_parity`), as
/// a Rust declaration.
const EXTENSION: rupal_extension::Extension = rupal_extension::Extension::new(
    "rupal_parity",
    rupal_extension::ExtensionKind::Module,
    rupal_extension::ExtensionPath::Root("modules/custom/rupal_parity"),
    &[
        ("name", rupal_extension::Val::Str("Rupal parity")),
        ("type", rupal_extension::Val::Str("module")),
        (
            "description",
            rupal_extension::Val::Str(
                "Test helper for the Rupal parity harness. Fixes the clock when $settings[rupal_parity_clock] is set.",
            ),
        ),
        ("package", rupal_extension::Val::Str("Testing")),
        ("core_version_requirement", rupal_extension::Val::Str("^12")),
    ],
);
rupal_extension::register!(EXTENSION);

/// `Drupal\rupal_parity\FixedTime`.
pub struct FixedTime {
    inner: Arc<dyn TimeInterface>,
    fixed: Option<i64>,
}

impl fmt::Debug for FixedTime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FixedTime")
            .field("fixed", &self.fixed)
            .finish_non_exhaustive()
    }
}

impl TimeInterface for FixedTime {
    fn request_time(&self) -> i64 {
        self.fixed.unwrap_or_else(|| self.inner.request_time())
    }

    fn request_micro_time(&self) -> f64 {
        self.fixed
            .map_or_else(|| self.inner.request_micro_time(), |t| t as f64)
    }

    fn current_time(&self) -> i64 {
        self.fixed.unwrap_or_else(|| self.inner.current_time())
    }

    fn current_micro_time(&self) -> f64 {
        self.fixed
            .map_or_else(|| self.inner.current_micro_time(), |t| t as f64)
    }
}

/// `rupal_parity.time` (`decorates: datetime.time`).
#[service(TimeService, decorates)]
fn fixed_time(
    inner: Arc<dyn TimeInterface>,
    settings: Option<Inject<SettingsService>>,
) -> FixedTime {
    FixedTime {
        inner,
        fixed: settings.and_then(|s| s.parity_clock),
    }
}
