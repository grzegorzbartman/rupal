//! `rupal_parity` decorates the core service `datetime.time`: the same
//! service ID, the same Rust lookup type, a fixed clock while the module is
//! enabled and `$settings['rupal_parity_clock']` is set.

// `allow-unwrap-in-tests` covers only `#[test]` functions, not helpers.
#![allow(clippy::unwrap_used)]

use rupal_kernel::{
    Clock, CoreExtension, Kernel, RequestContext, RequestTime, Settings, TimeService,
};
use std::sync::Arc;

rupal_kernel::link_modules!(rupal_module_rupal_parity);

const CLOCK: i64 = 1_767_225_600;

fn kernel(parity_clock: Option<i64>) -> Kernel {
    let settings = Settings {
        parity_clock,
        ..Settings::default()
    };
    Kernel::boot_with_settings(CoreExtension::default(), Arc::new(settings)).unwrap()
}

#[test]
fn core_time_without_the_module() {
    let kernel = kernel(Some(CLOCK));
    let time = kernel.snapshot().services().get::<TimeService>().unwrap();
    assert!(time.current_time() > CLOCK);
    let providers: Vec<_> = kernel
        .snapshot()
        .services()
        .registry()
        .providers::<TimeService>()
        .iter()
        .map(|p| (p.module.as_str(), p.identifier))
        .collect();
    assert_eq!(providers, [("core", "rupal_kernel::services::time")]);
}

#[test]
fn the_module_decorates_core_time() {
    let kernel = kernel(Some(CLOCK));
    let snapshot = kernel.install(&["rupal_parity"]).unwrap();
    let time = snapshot.services().get::<TimeService>().unwrap();
    assert_eq!(time.request_time(), CLOCK);
    assert_eq!(time.current_time(), CLOCK);
    assert_eq!(time.current_micro_time(), CLOCK as f64);

    // Uninstall: the next snapshot has the undecorated core service again.
    let snapshot = kernel.uninstall(&["rupal_parity"]).unwrap();
    let time = snapshot.services().get::<TimeService>().unwrap();
    assert!(time.current_time() > CLOCK);
}

#[tokio::test]
async fn without_the_setting_the_inner_time_is_used() {
    let kernel = kernel(None);
    let snapshot = kernel.install(&["rupal_parity"]).unwrap();
    let context = RequestContext {
        snapshot: Arc::clone(&snapshot),
        settings: Arc::clone(kernel.settings()),
        time: RequestTime::start(Clock::Fixed(42)),
    };
    let request_time = context
        .scope(async {
            RequestContext::with(|c| {
                c.snapshot
                    .services()
                    .get::<TimeService>()
                    .map(|t| t.request_time())
            })
        })
        .await;
    // The core service reads the request time of the current request.
    assert_eq!(request_time, Some(Ok(42)));
}
