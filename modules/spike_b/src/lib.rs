//! Spike S4 test module B. Implements the hooks of `spike_a`.

use rupal_hook::hook;
use spike_a::{SpikeAlter, SpikeInfo, SpikeInfoArgs, SpikeLog};

rupal_hook::module!("spike_b", dependencies = ["spike_a"]);

#[hook(SpikeAlter)]
fn spike_alter(log: &mut SpikeLog) {
    log.calls.push("spike_b");
}

/// A second implementation of the same hook. `spike_c` removes it with a
/// `remove_hook!` rule (Drupal `#[RemoveHook]`).
#[hook(SpikeAlter)]
fn spike_alter_extra(log: &mut SpikeLog) {
    log.calls.push("spike_b_extra");
}

#[hook(SpikeInfo, order = first)]
fn spike_info(args: &mut SpikeInfoArgs<'_>) -> String {
    format!("{}b", args.prefix)
}

// --- Services and plugins ---

use rupal_plugin::{CreateArgs, CreatePlugin, Derivative, DeriveArgs, PluginError, plugin};
use rupal_service::service;
use spike_a::plugins::{SpikePlugin, SpikePluginDefinition, SpikePluginInterface};
use spike_a::services::{Greeter, GreeterService, NamesService};
use std::borrow::Cow;
use std::sync::Arc;

/// Decorates `spike_a.greeter` (Drupal `decorates: spike_a.greeter`).
struct Exclaim(Arc<dyn Greeter>);

impl Greeter for Exclaim {
    fn greet(&self) -> String {
        format!("{}!", self.0.greet())
    }
}

#[service(GreeterService, decorates)]
fn exclaim(inner: Arc<dyn Greeter>) -> Exclaim {
    Exclaim(inner)
}

/// A second decorator with a higher priority: it wraps first (inner).
struct Polite(Arc<dyn Greeter>);

impl Greeter for Polite {
    fn greet(&self) -> String {
        format!("{}, please", self.0.greet())
    }
}

#[service(GreeterService, decorates, priority = 10)]
fn polite(inner: Arc<dyn Greeter>) -> Polite {
    Polite(inner)
}

/// One derivative for each name of `spike_a.names` (a Drupal deriver that
/// reads config).
fn name_derivatives(
    args: DeriveArgs<'_, SpikePlugin>,
) -> Result<Vec<Derivative<SpikePlugin>>, PluginError> {
    let names = args.services.get::<NamesService>()?;
    Ok(names
        .names()
        .into_iter()
        .map(|name| Derivative {
            definition: SpikePluginDefinition {
                label: Cow::Owned(format!("{} {name}", args.base.label)),
                ..args.base.clone()
            },
            id: name,
        })
        .collect())
}

/// A plugin with a deriver: its IDs are `b_derived:<name>`.
#[plugin(SpikePlugin, id = "b_derived", deriver = name_derivatives, definition = SpikePluginDefinition {
    label: Cow::Borrowed("B derived"),
    weight: 5,
})]
#[derive(Debug)]
pub struct BDerived {
    id: String,
}

impl CreatePlugin<SpikePlugin> for BDerived {
    fn create(args: CreateArgs<'_, SpikePlugin>) -> Result<Self, PluginError> {
        Ok(Self {
            id: args.plugin_id.to_string(),
        })
    }
}

impl SpikePluginInterface for BDerived {
    fn label(&self) -> String {
        self.id.clone()
    }
}
