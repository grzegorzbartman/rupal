//! Spike S4 test module A. It declares two hooks (like a Drupal module that
//! has a `spike_a.api.php`) and implements them.

use rupal_hook::{declare_hook, hook};

rupal_hook::module!("spike_a");

pub mod plugins;
pub mod services;

/// The data of `hook_spike_alter()`: a call log.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct SpikeLog {
    /// One entry for each implementation that ran.
    pub calls: Vec<&'static str>,
}

declare_hook! {
    /// `hook_spike_alter(&$log)`: an alter hook. Each implementation adds its name.
    pub struct SpikeAlter: "spike_alter" {
        context<'a> = SpikeLog;
        output = ();
    }
}

/// The context of `hook_spike_info()`: borrowed data, to show contexts with a lifetime.
#[derive(Debug)]
pub struct SpikeInfoArgs<'a> {
    /// A prefix that implementations put before their item.
    pub prefix: &'a str,
}

declare_hook! {
    /// `hook_spike_info()`: an info hook. Each implementation returns one item
    /// (Drupal merges the returned arrays).
    pub struct SpikeInfo: "spike_info" {
        context<'a> = SpikeInfoArgs<'a>;
        output = String;
    }
}

#[hook(SpikeAlter)]
fn spike_alter(log: &mut SpikeLog) {
    log.calls.push("spike_a");
}

#[hook(SpikeInfo)]
fn spike_info(args: &mut SpikeInfoArgs<'_>) -> String {
    format!("{}a", args.prefix)
}
