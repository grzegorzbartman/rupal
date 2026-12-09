//! Spike S4 test module C. Shows ordering and removal rules:
//! - its own implementation runs before `spike_a` (`order = before(spike_a)`),
//! - it removes `spike_b::spike_alter_extra` (Drupal `#[RemoveHook]`),
//! - it moves `spike_a::spike_info` to the end (Drupal `#[ReorderHook]`).
//!
//! The rules apply only while `spike_c` is enabled.

use rupal_hook::{Order, hook};
use spike_a::{SpikeAlter, SpikeInfo, SpikeLog};

rupal_hook::module!("spike_c", dependencies = ["spike_a"]);

#[hook(SpikeAlter, order = before(spike_a))]
fn spike_alter(log: &mut SpikeLog) {
    log.calls.push("spike_c");
}

rupal_hook::remove_hook!(SpikeAlter, "spike_b::spike_alter_extra");
rupal_hook::reorder_hook!(SpikeInfo, "spike_a::spike_info", Order::Last);

// --- Services and plugins ---

use rupal_plugin::Definitions;
use rupal_service::service;
use spike_a::plugins::{SpikePlugin, SpikePluginInfoAlter};
use spike_a::services::{Greeter, GreeterService};
use std::borrow::Cow;

/// Replaces the definition of `spike_a.greeter` (Drupal: a later module
/// defines the same service ID). Decorators of other modules still apply.
struct Howdy;

impl Greeter for Howdy {
    fn greet(&self) -> String {
        "howdy".to_owned()
    }
}

#[service(GreeterService, replace)]
fn howdy() -> Howdy {
    Howdy
}

/// `hook_spike_plugin_info_alter()`: relabels `a_plain`, removes `b_derived:two`.
#[hook(SpikePluginInfoAlter)]
fn spike_plugin_info_alter(definitions: &mut Definitions<SpikePlugin>) {
    if let Some(def) = definitions.get_mut("a_plain") {
        def.definition.label = Cow::Borrowed("A altered");
    }
    definitions.remove("b_derived:two");
}
