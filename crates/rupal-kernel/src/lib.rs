//! Rupal kernel (Drupal `DrupalKernel`, `ModuleHandler`, `ModuleInstaller`).
//!
//! 3:
//! - all modules are compiled in and register their items with `inventory`;
//! - `core.extension` says which modules are enabled;
//! - a [`RegistrySnapshot`] holds the registries filtered by the enabled modules;
//! - [`Kernel::install`] and [`Kernel::uninstall`] build a new snapshot and
//!   swap it in atomically ([`arc_swap::ArcSwap`]). A request keeps the
//!   snapshot that it took at its start.

mod context;
mod extension;
mod kernel;
mod services;
mod settings;
mod site;
pub mod thread_scope;
mod time;
mod time_service;
pub mod version;

pub use context::RequestContext;
pub use extension::{CoreExtension, ExtensionError, module_weight_sort};
pub use kernel::{Kernel, KernelError, RegistrySnapshot};
pub use services::{SettingsService, SystemTime, TimeInterface, TimeService};
pub use settings::{
    DatabaseInfo, Driver, HttpClientConfig, HttpProxyConfig, Settings, SettingsError, UploadLimits,
    parse_ini_quantity,
};
pub use site::{BootReport, find_site_path};
pub use time::{Clock, RequestTime};
pub use time_service::{ContextTime, ManualTime};

/// Makes sure that the linker keeps the `inventory` items of module crates.
///
/// A crate that is only listed in `Cargo.toml` but never named in the code is
/// not linked, so its hooks do not exist at runtime. Name each module crate
/// once in the binary:
///
/// ```ignore
/// rupal_kernel::link_modules!(node, user, my_contrib_module);
/// ```
#[macro_export]
macro_rules! link_modules {
    ($($krate:ident),* $(,)?) => {
        $(
            #[allow(unused_imports)]
            use $krate as _;
        )*
    };
}
