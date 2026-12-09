//! Spike S6: a contrib module outside the Rupal workspace. It depends on the
//! `rupal` facade only and uses all three registries: a hook, a service
//! decorator and a plugin. It also declares its own hook and service, which
//! other modules can implement and use (`docs/guides/contrib-porting.md`).

use rupal::hook::hook;
use rupal::plugin::{CreateArgs, CreatePlugin, PluginError, plugin};
use rupal::service::service;
use spike_a::plugins::{SpikePlugin, SpikePluginDefinition, SpikePluginInterface};
use spike_a::services::{Greeter, GreeterService};
use spike_a::{SpikeAlter, SpikeLog};
use std::borrow::Cow;
use std::sync::Arc;

rupal::hook::module!("contrib_hello", dependencies = ["spike_a"]);

/// Runs after all other implementations (Drupal `#[Hook('spike_alter', order: Order::Last)]`).
#[hook(SpikeAlter, order = last)]
fn spike_alter(log: &mut SpikeLog) {
    log.calls.push("contrib_hello");
}

/// Decorates `spike_a.greeter` (Drupal `decorates: spike_a.greeter`).
struct Contrib(Arc<dyn Greeter>);

impl Greeter for Contrib {
    fn greet(&self) -> String {
        format!("{} from contrib", self.0.greet())
    }
}

#[service(GreeterService, decorates)]
fn contrib_greeter(inner: Arc<dyn Greeter>) -> Contrib {
    Contrib(inner)
}

/// A `spike` plugin.
#[plugin(SpikePlugin, id = "contrib_plugin", definition = SpikePluginDefinition {
    label: Cow::Borrowed("Contrib"),
    weight: 0,
})]
#[derive(Debug)]
pub struct ContribPlugin;

impl CreatePlugin<SpikePlugin> for ContribPlugin {
    fn create(_args: CreateArgs<'_, SpikePlugin>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl SpikePluginInterface for ContribPlugin {
    fn label(&self) -> String {
        "contrib".to_owned()
    }
}

// --- The module's own API (Drupal: `contrib_hello.api.php` and
// `contrib_hello.services.yml`). Other modules depend on this crate to use it.

/// The context of `hook_contrib_hello_info()`: borrowed data.
#[derive(Debug)]
pub struct HelloInfoArgs<'a> {
    /// The site name that implementations can use.
    pub site_name: &'a str,
}

rupal::hook::declare_hook! {
    /// `hook_contrib_hello_info()`: an info hook. Each implementation returns
    /// one line. The caller gets the lines in module order.
    pub struct HelloInfo: "contrib_hello_info" {
        context<'a> = HelloInfoArgs<'a>;
        output = String;
    }
}

/// The module implements its own hook (PHP: `#[Hook('contrib_hello_info')]`).
#[hook(HelloInfo)]
fn contrib_hello_info(args: &mut HelloInfoArgs<'_>) -> String {
    format!("contrib_hello on {}", args.site_name)
}

/// The interface of the `contrib_hello.banner` service.
pub trait Banner: Send + Sync {
    /// A banner text.
    fn banner(&self) -> String;
}

rupal::service::declare_service! {
    /// `contrib_hello.banner` (`arguments: ['@spike_a.greeter']`).
    pub struct BannerService: "contrib_hello.banner" => dyn Banner;
}

/// The default `contrib_hello.banner`. It uses a service of another module.
struct GreeterBanner(Arc<dyn Greeter>);

impl Banner for GreeterBanner {
    fn banner(&self) -> String {
        format!("*** {} ***", self.0.greet())
    }
}

#[service(BannerService)]
fn banner(greeter: rupal::service::Inject<GreeterService>) -> GreeterBanner {
    GreeterBanner(greeter.0)
}
