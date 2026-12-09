//! A test plugin type: `spike` with an alter hook
//! (`hook_spike_plugin_info_alter`).

use rupal_hook::declare_hook;
use rupal_plugin::{
    CreateArgs, CreatePlugin, Definitions, PluginError, declare_plugin_type, plugin,
};
use std::borrow::Cow;

/// The instance interface of `spike` plugins.
pub trait SpikePluginInterface {
    /// The plugin's output.
    fn label(&self) -> String;
}

/// The definition of a `spike` plugin (the PHP attribute fields).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpikePluginDefinition {
    /// The label.
    pub label: Cow<'static, str>,
    /// A weight.
    pub weight: i32,
}

declare_hook! {
    /// `hook_spike_plugin_info_alter(&$definitions)`.
    pub struct SpikePluginInfoAlter: "spike_plugin_info_alter" {
        context<'a> = Definitions<SpikePlugin>;
        output = ();
    }
}

declare_plugin_type! {
    /// `plugin.manager.spike`
    pub struct SpikePlugin: "spike" {
        definition = SpikePluginDefinition;
        instance = dyn SpikePluginInterface;
        configuration = String;
        alter = SpikePluginInfoAlter;
    }
}

/// A plain plugin of `spike_a`.
#[plugin(SpikePlugin, id = "a_plain", definition = SpikePluginDefinition {
    label: Cow::Borrowed("A plain"),
    weight: 0,
})]
#[derive(Debug)]
pub struct APlain {
    label: String,
    suffix: String,
}

impl CreatePlugin<SpikePlugin> for APlain {
    fn create(args: CreateArgs<'_, SpikePlugin>) -> Result<Self, PluginError> {
        if args.configuration == "bad" {
            return Err(PluginError::Configuration {
                plugin_id: args.plugin_id.to_string(),
                message: "bad configuration".to_owned(),
            });
        }
        Ok(Self {
            label: args.definition.label.to_string(),
            suffix: args.configuration,
        })
    }
}

impl SpikePluginInterface for APlain {
    fn label(&self) -> String {
        format!("{} {}", self.label, self.suffix)
    }
}
