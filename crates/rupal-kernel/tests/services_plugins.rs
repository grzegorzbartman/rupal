//! Phase 1.4: services and plugins in the registry snapshot, filtered
//! by the enabled modules, changed at runtime by install and uninstall.

// `allow-unwrap-in-tests` covers only `#[test]` functions, not helpers.
#![allow(clippy::unwrap_used)]

use rupal_kernel::{CoreExtension, Kernel, RegistrySnapshot, SettingsService};
use rupal_plugin::PluginError;
use rupal_service::ServiceError;
use spike_a::plugins::SpikePlugin;
use spike_a::services::{CycleA, GreeterService, NamesService};
use std::sync::Arc;

rupal_kernel::link_modules!(spike_a, spike_b, spike_c);

fn boot(modules: &[&str]) -> Kernel {
    let kernel = Kernel::boot(CoreExtension::default()).unwrap();
    if !modules.is_empty() {
        kernel.install(modules).unwrap();
    }
    kernel
}

fn greet(snapshot: &RegistrySnapshot) -> Result<String, ServiceError> {
    Ok(snapshot.services().get::<GreeterService>()?.greet())
}

fn plugin_ids(snapshot: &RegistrySnapshot) -> Vec<String> {
    snapshot
        .plugins::<SpikePlugin>()
        .definitions()
        .unwrap()
        .keys()
        .map(ToString::to_string)
        .collect()
}

#[test]
fn service_with_a_dependency() {
    let kernel = boot(&["spike_a"]);
    let snapshot = kernel.snapshot();
    assert_eq!(greet(&snapshot).unwrap(), "hello one and two");
    let ids: Vec<_> = snapshot.services().registry().service_ids().collect();
    assert_eq!(
        ids,
        [
            // `datetime.time` is a core service: always enabled.
            "datetime.time",
            "spike_a.cycle_a",
            "spike_a.cycle_b",
            "spike_a.greeter",
            "spike_a.names"
        ]
    );
}

#[test]
fn no_module_no_service() {
    let kernel = boot(&[]);
    let snapshot = kernel.snapshot();
    assert!(!snapshot.services().has::<GreeterService>());
    assert_eq!(
        greet(&snapshot),
        Err(ServiceError::NotProvided("spike_a.greeter"))
    );
}

#[test]
fn services_are_lazy_and_shared_per_snapshot() {
    let kernel = boot(&["spike_a"]);
    let snapshot = kernel.snapshot();
    let first = snapshot.services().get::<NamesService>().unwrap();
    let second = snapshot.services().get::<NamesService>().unwrap();
    assert!(Arc::ptr_eq(&first, &second));
    // A new snapshot is a new container (Drupal: container rebuild).
    let next = kernel.install(&["spike_b"]).unwrap();
    let third = next.services().get::<NamesService>().unwrap();
    assert!(!Arc::ptr_eq(&first, &third));
}

#[test]
fn decorators_wrap_in_priority_order() {
    // spike_b: `polite` (priority 10) wraps first, then `exclaim` (0).
    let kernel = boot(&["spike_a", "spike_b"]);
    assert_eq!(
        greet(&kernel.snapshot()).unwrap(),
        "hello one and two, please!"
    );
    let providers: Vec<_> = kernel
        .snapshot()
        .services()
        .registry()
        .providers::<GreeterService>()
        .iter()
        .map(|p| p.identifier)
        .collect();
    assert_eq!(
        providers,
        [
            "spike_a::services::greeter",
            "spike_b::polite",
            "spike_b::exclaim"
        ]
    );
}

#[test]
fn replacement_keeps_the_decorators_and_uninstall_removes_them() {
    let kernel = boot(&["spike_a", "spike_b", "spike_c"]);
    let before = kernel.snapshot();
    assert_eq!(greet(&before).unwrap(), "howdy, please!");

    let after_b = kernel.uninstall(&["spike_b"]).unwrap();
    assert_eq!(greet(&after_b).unwrap(), "howdy");
    let after_c = kernel.uninstall(&["spike_c"]).unwrap();
    assert_eq!(greet(&after_c).unwrap(), "hello one and two");
    // A request that holds the old snapshot keeps the old services.
    assert_eq!(greet(&before).unwrap(), "howdy, please!");
}

#[test]
fn circular_dependencies_are_an_error() {
    let kernel = boot(&["spike_a"]);
    let error = kernel.snapshot().services().get::<CycleA>().err();
    assert_eq!(
        error,
        Some(ServiceError::Circular(vec![
            "spike_a.cycle_a",
            "spike_a.cycle_b",
            "spike_a.cycle_a"
        ]))
    );
    // The failed construction leaves no state behind.
    assert!(kernel.snapshot().services().get::<GreeterService>().is_ok());
}

#[test]
fn plugins_follow_the_enabled_modules() {
    let kernel = boot(&["spike_a"]);
    assert_eq!(plugin_ids(&kernel.snapshot()), ["a_plain"]);

    let with_b = kernel.install(&["spike_b"]).unwrap();
    assert_eq!(
        plugin_ids(&with_b),
        ["a_plain", "b_derived:one", "b_derived:two"]
    );

    let removed = kernel.uninstall(&["spike_b"]).unwrap();
    assert_eq!(plugin_ids(&removed), ["a_plain"]);
    let missing = removed
        .plugins::<SpikePlugin>()
        .create_instance("b_derived:one", String::new())
        .err();
    assert_eq!(
        missing.map(|e| e.to_string()),
        Some(r#"the "spike" plugin "b_derived:one" does not exist"#.to_owned())
    );
}

#[test]
fn definitions_and_instances() {
    let kernel = boot(&["spike_a", "spike_b"]);
    let snapshot = kernel.snapshot();
    let manager = snapshot.plugins::<SpikePlugin>();

    let derived = manager.get_definition("b_derived:one").unwrap();
    assert_eq!(derived.id().base_id(), "b_derived");
    assert_eq!(derived.provider.as_str(), "spike_b");
    assert_eq!(derived.definition.label, "B derived one");
    assert_eq!(derived.definition.weight, 5);
    assert_eq!(
        manager
            .create_instance("b_derived:two", String::new())
            .unwrap()
            .label(),
        "b_derived:two"
    );

    let plain = manager.create_instance("a_plain", "x".to_owned()).unwrap();
    assert_eq!(plain.label(), "A plain x");
    assert!(matches!(
        manager.create_instance("a_plain", "bad".to_owned()),
        Err(PluginError::Configuration { .. })
    ));
    assert!(matches!(
        manager.get_definition("b_derived"),
        Err(PluginError::NotFound { .. })
    ));
    assert!(manager.has_definition("a_plain").unwrap());
}

#[test]
fn alter_hook_changes_definitions_while_its_module_is_enabled() {
    let kernel = boot(&["spike_a", "spike_b", "spike_c"]);
    let snapshot = kernel.snapshot();
    assert_eq!(plugin_ids(&snapshot), ["a_plain", "b_derived:one"]);
    let manager = snapshot.plugins::<SpikePlugin>();
    assert_eq!(
        manager.get_definition("a_plain").unwrap().definition.label,
        "A altered"
    );
    // The definitions are cached; clearing recomputes the same result.
    let cached = manager.definitions().unwrap();
    assert!(Arc::ptr_eq(&cached, &manager.definitions().unwrap()));
    manager.clear_cached_definitions();
    assert!(!Arc::ptr_eq(&cached, &manager.definitions().unwrap()));

    let without_c = kernel.uninstall(&["spike_c"]).unwrap();
    assert_eq!(
        without_c
            .plugins::<SpikePlugin>()
            .get_definition("a_plain")
            .unwrap()
            .definition
            .label,
        "A plain"
    );
}

#[test]
fn settings_is_a_synthetic_service_in_each_snapshot() {
    let settings = rupal_kernel::Settings {
        hash_salt: "salt".to_owned(),
        ..rupal_kernel::Settings::default()
    };
    let kernel = Kernel::boot_with_settings(CoreExtension::default(), Arc::new(settings)).unwrap();
    let after_install = kernel.install(&["spike_a"]).unwrap();
    for snapshot in [kernel.snapshot(), after_install] {
        let services = snapshot.services();
        assert!(services.has::<SettingsService>());
        assert_eq!(services.get::<SettingsService>().unwrap().hash_salt, "salt");
        assert_eq!(
            services.set_synthetic::<SettingsService>(Arc::new(rupal_kernel::Settings::default())),
            Err(ServiceError::AlreadySet("settings"))
        );
    }
}
