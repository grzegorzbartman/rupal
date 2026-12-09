//! Rupal: a Rust implementation of Drupal core 12.0.0-rc1.
//!
//! This facade crate re-exports the public API of the Rupal crates. A
//! contrib module can depend on `rupal` alone:
//!
//! ```toml
//! [dependencies]
//! rupal = "=<rupal version>"
//! ```
//!
//! ```ignore
//! rupal::hook::module!("my_module");
//!
//! #[rupal::hook::hook(SomeHook)]
//! fn some_hook(ctx: &mut SomeContext) {}
//!
//! #[rupal::service::service(SomeService, decorates)]
//! fn decorate(inner: Arc<dyn SomeInterface>) -> MyDecorator { MyDecorator(inner) }
//!
//! #[rupal::plugin::plugin(SomePluginType, id = "my_plugin", definition = ...)]
//! struct MyPlugin;
//! ```
//!
//! The attribute macros read the calling crate's `Cargo.toml`: with a
//! dependency on `rupal` (and none on `rupal-hook`, `rupal-service`,
//! `rupal-plugin`), they emit `::rupal::hook::...` paths.

pub use rupal_component as component;
pub use rupal_hook as hook;
pub use rupal_kernel as kernel;
pub use rupal_plugin as plugin;
pub use rupal_service as service;

/// The Drupal core version that Rupal implements.
pub const DRUPAL_REFERENCE_VERSION: &str = rupal_kernel::version::DRUPAL_CORE_VERSION;
