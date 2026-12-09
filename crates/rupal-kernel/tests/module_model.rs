//! Spike S4: enable and uninstall modules at runtime with registry filtering.

// `allow-unwrap-in-tests` covers only `#[test]` functions, not helpers.
#![allow(clippy::unwrap_used)]

use rupal_kernel::{CoreExtension, Kernel, KernelError, RegistrySnapshot};
use spike_a::{SpikeAlter, SpikeInfo, SpikeInfoArgs, SpikeLog};
use std::sync::{Arc, Barrier};
use std::thread;

rupal_kernel::link_modules!(spike_a, spike_b, spike_c);

const A_AND_B: &str = "
module:
  spike_b: 0
  spike_a: 0
theme:
  stark: 0
profile: null
";

fn alter_calls(snapshot: &RegistrySnapshot) -> Vec<&'static str> {
    let mut log = SpikeLog::default();
    snapshot.hooks().invoke_all::<SpikeAlter>(&mut log);
    log.calls
}

fn info(snapshot: &RegistrySnapshot) -> Vec<String> {
    let prefix = String::from("x-");
    let mut args = SpikeInfoArgs { prefix: &prefix };
    snapshot.hooks().invoke_all::<SpikeInfo>(&mut args)
}

fn boot(yaml: &str) -> Kernel {
    Kernel::boot(CoreExtension::from_yaml(yaml).unwrap()).unwrap()
}

#[test]
fn enabled_modules_fire_in_module_list_order() {
    let kernel = boot(A_AND_B);
    let snapshot = kernel.snapshot();
    let modules: Vec<_> = snapshot.module_list().iter().map(|m| m.as_str()).collect();
    assert_eq!(modules, ["spike_a", "spike_b"]);
    assert_eq!(
        alter_calls(&snapshot),
        ["spike_a", "spike_b", "spike_b_extra"]
    );
    // spike_b::spike_info declares `order = first`.
    assert_eq!(info(&snapshot), ["x-b", "x-a"]);
}

#[test]
fn weights_change_the_order() {
    let kernel = boot("module:\n  spike_a: 5\n  spike_b: -1\n");
    assert_eq!(
        alter_calls(&kernel.snapshot()),
        ["spike_b", "spike_b_extra", "spike_a"]
    );
}

#[test]
fn uninstall_at_runtime_removes_implementations() {
    let kernel = boot(A_AND_B);
    let after = kernel.uninstall(&["spike_b"]).unwrap();
    assert_eq!(alter_calls(&after), ["spike_a"]);
    assert_eq!(alter_calls(&kernel.snapshot()), ["spike_a"]);
    assert!(!kernel.snapshot().module_exists("spike_b"));
    assert!(!kernel.core_extension().has_module("spike_b"));
    assert_eq!(info(&after), ["x-a"]);
}

#[test]
fn install_applies_order_remove_and_reorder_rules() {
    let kernel = boot(A_AND_B);
    let after = kernel.install(&["spike_c"]).unwrap();
    // spike_c: `order = before(spike_a)`, and it removes spike_b::spike_alter_extra.
    assert_eq!(alter_calls(&after), ["spike_c", "spike_a", "spike_b"]);
    // spike_c moves spike_a::spike_info last (ReorderHook).
    assert_eq!(info(&after), ["x-b", "x-a"]);

    // The rules end with spike_c.
    let back = kernel.uninstall(&["spike_c"]).unwrap();
    assert_eq!(alter_calls(&back), ["spike_a", "spike_b", "spike_b_extra"]);
}

#[test]
fn install_pulls_in_dependencies() {
    let kernel = boot("module: {}\n");
    assert!(alter_calls(&kernel.snapshot()).is_empty());
    let after = kernel.install(&["spike_b"]).unwrap();
    assert_eq!(alter_calls(&after), ["spike_a", "spike_b", "spike_b_extra"]);
}

#[test]
fn uninstall_refuses_a_required_module() {
    let kernel = boot(A_AND_B);
    let err = kernel.uninstall(&["spike_a"]).unwrap_err();
    assert_eq!(
        err,
        KernelError::RequiredBy {
            module: "spike_a".into(),
            dependents: vec!["spike_b".into()],
        }
    );
    // Nothing changed.
    assert_eq!(kernel.snapshot().generation(), 0);
    // Both together work.
    kernel.uninstall(&["spike_a", "spike_b"]).unwrap();
    assert!(alter_calls(&kernel.snapshot()).is_empty());
}

#[test]
fn unknown_module_is_an_error() {
    let err =
        Kernel::boot(CoreExtension::from_yaml("module:\n  not_here: 0\n").unwrap()).unwrap_err();
    assert_eq!(err, KernelError::NotCompiledIn("not_here".into()));
    let kernel = boot(A_AND_B);
    assert_eq!(
        kernel.install(&["not_here"]).unwrap_err(),
        KernelError::NotCompiledIn("not_here".into())
    );
}

#[test]
fn single_module_invoke() {
    let kernel = boot(A_AND_B);
    let snapshot = kernel.snapshot();
    let b = snapshot.module_list()[1];
    let mut log = SpikeLog::default();
    snapshot.hooks().invoke::<SpikeAlter>(b, &mut log);
    assert_eq!(log.calls, ["spike_b", "spike_b_extra"]);
    assert!(snapshot.hooks().has_implementations::<SpikeAlter>());
}

/// A request that took the snapshot before an uninstall still sees the old
/// module list until it ends.
#[test]
fn in_flight_request_keeps_its_snapshot() {
    let kernel = Arc::new(boot(A_AND_B));
    let taken = Arc::new(Barrier::new(2));
    let uninstalled = Arc::new(Barrier::new(2));

    let request = {
        let kernel = Arc::clone(&kernel);
        let taken = Arc::clone(&taken);
        let uninstalled = Arc::clone(&uninstalled);
        thread::spawn(move || {
            let snapshot = kernel.snapshot(); // start of the request
            let before = alter_calls(&snapshot);
            taken.wait();
            uninstalled.wait();
            let after = alter_calls(&snapshot); // same request, after the uninstall
            let next_request = alter_calls(&kernel.snapshot());
            (before, after, next_request)
        })
    };

    taken.wait();
    kernel.uninstall(&["spike_b"]).unwrap();
    uninstalled.wait();

    let (before, after, next_request) = request.join().unwrap();
    assert_eq!(before, ["spike_a", "spike_b", "spike_b_extra"]);
    assert_eq!(after, ["spike_a", "spike_b", "spike_b_extra"]);
    assert_eq!(next_request, ["spike_a"]);
}

/// Many readers and one writer that toggles spike_b and spike_c. Each reader
/// must see one of the consistent states, never a mix.
#[test]
fn concurrent_requests_see_consistent_snapshots() {
    let kernel = Arc::new(boot(A_AND_B));
    let valid: [&[&str]; 4] = [
        &["spike_a", "spike_b", "spike_b_extra"],
        &["spike_a"],
        &["spike_c", "spike_a", "spike_b"],
        &["spike_c", "spike_a"],
    ];
    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let readers: Vec<_> = (0..4)
        .map(|_| {
            let kernel = Arc::clone(&kernel);
            let stop = Arc::clone(&stop);
            thread::spawn(move || {
                let mut seen = std::collections::BTreeSet::new();
                let mut n = 0u64;
                while !stop.load(std::sync::atomic::Ordering::Relaxed) || n < 100 {
                    let snapshot = kernel.snapshot();
                    let calls = alter_calls(&snapshot);
                    let modules: Vec<_> =
                        snapshot.module_list().iter().map(|m| m.as_str()).collect();
                    // The hook result agrees with the module list of the same snapshot.
                    assert_eq!(calls.contains(&"spike_b"), modules.contains(&"spike_b"));
                    assert_eq!(calls.contains(&"spike_c"), modules.contains(&"spike_c"));
                    seen.insert(calls);
                    n += 1;
                }
                (seen, n)
            })
        })
        .collect();

    for i in 0..200 {
        if i % 2 == 0 {
            kernel.uninstall(&["spike_b"]).unwrap();
        } else {
            kernel.install(&["spike_b"]).unwrap();
        }
        if i % 7 == 0 {
            if kernel.snapshot().module_exists("spike_c") {
                kernel.uninstall(&["spike_c"]).unwrap();
            } else {
                kernel.install(&["spike_c"]).unwrap();
            }
        }
    }
    stop.store(true, std::sync::atomic::Ordering::Relaxed);

    for reader in readers {
        let (seen, n) = reader.join().unwrap();
        assert!(n >= 100);
        for calls in seen {
            assert!(
                valid.contains(&calls.as_slice()),
                "inconsistent state: {calls:?}"
            );
        }
    }
}

#[test]
fn core_extension_from_drupal_fixture() {
    // core/tests/fixtures/config_install/multilingual/core.extension.yml (Drupal 12.0.0-rc1).
    let yaml = include_str!("fixtures/core.extension.multilingual.yml");
    let ext = CoreExtension::from_yaml(yaml).unwrap();
    let names: Vec<_> = ext.modules().iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names.first(), Some(&"block"));
    assert_eq!(
        &names[names.len() - 2..],
        ["views", "testing_config_install_multilingual"]
    );
    assert_eq!(ext.profile(), Some("testing_config_install_multilingual"));
    assert_eq!(ext.themes(), [("stark".to_owned(), 0)]);
    // Round trip.
    let again = CoreExtension::from_yaml(&ext.to_yaml().unwrap()).unwrap();
    assert_eq!(again, ext);
    // Boot fails with a clear error: these modules are not compiled in yet.
    assert_eq!(
        Kernel::boot(ext).unwrap_err(),
        KernelError::NotCompiledIn("block".into())
    );
}
