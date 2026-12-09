//! Rupal plugin system (Drupal `Drupal\Component\Plugin`,
//! `DefaultPluginManager`, plugin attributes, derivers).
//!
//! Same pattern
//! as hooks:
//!
//! - each plugin type is one Rust type, made with [`declare_plugin_type!`]
//!   (Drupal: the plugin manager and its attribute class). It fixes the
//!   definition struct, the instance trait and the configuration type;
//! - each plugin is an `inventory` item of that type, registered with
//!   [`plugin`] on the implementing struct, and carries its module;
//! - [`PluginRegistry`] keeps, for the enabled modules, the indices of the
//!   enabled plugins of each type;
//! - [`PluginManager`] gives `definitions()`, `get_definition()` and
//!   `create_instance()`, runs derivers and the alter hook.
//!
//! ```
//! use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, PluginManager, PluginRegistry, plugin};
//! use std::borrow::Cow;
//!
//! rupal_hook::module!("my_module");
//!
//! pub trait BlockPlugin {
//!     fn build(&self) -> String;
//! }
//!
//! #[derive(Debug, Clone)]
//! pub struct BlockDefinition {
//!     pub admin_label: Cow<'static, str>,
//! }
//!
//! rupal_plugin::declare_plugin_type! {
//!     /// `plugin.manager.block`
//!     pub struct Block: "block" {
//!         definition = BlockDefinition;
//!         instance = dyn BlockPlugin;
//!         configuration = String;
//!     }
//! }
//!
//! #[plugin(Block, id = "hello_block", definition = BlockDefinition {
//!     admin_label: Cow::Borrowed("Hello"),
//! })]
//! struct HelloBlock {
//!     name: String,
//! }
//!
//! impl CreatePlugin<Block> for HelloBlock {
//!     fn create(args: CreateArgs<'_, Block>) -> Result<Self, PluginError> {
//!         Ok(Self { name: args.configuration })
//!     }
//! }
//!
//! impl BlockPlugin for HelloBlock {
//!     fn build(&self) -> String {
//!         format!("Hello {}", self.name)
//!     }
//! }
//!
//! fn main() -> Result<(), PluginError> {
//!     let modules = [__RUPAL_MODULE];
//!     let registry = PluginRegistry::build(&modules).unwrap();
//!     let hooks = rupal_hook::HookRegistry::build(&modules).unwrap();
//!     let services = rupal_service::ServiceContainer::build(&modules).unwrap();
//!     let blocks = PluginManager::<Block>::new(&registry, &hooks, &services);
//!     assert_eq!(blocks.get_definition("hello_block")?.definition.admin_label, "Hello");
//!     let block = blocks.create_instance("hello_block", "world".to_owned())?;
//!     assert_eq!(block.build(), "Hello world");
//!     Ok(())
//! }
//! ```

// The proc macros emit `::rupal_plugin::...` paths; this makes them work
// inside this crate's own tests and doc tests too.
extern crate self as rupal_plugin;

mod error;
mod manager;
mod plugin;

pub use error::{PluginError, PluginRegistryError};
pub use manager::{PluginManager, PluginRegistry};
#[doc(hidden)]
pub use plugin::{__collect_all, __registration_metas, __slot_of};
pub use plugin::{
    CreateArgs, CreatePlugin, DERIVATIVE_SEPARATOR, Definitions, Derivative, DeriveArgs, Deriver,
    Factory, PluginDefinition, PluginId, PluginRegistration, PluginType, PluginTypeDefinition,
    RegistrationMeta, compiled_in,
};
pub use rupal_macros::plugin;

/// Items that the macros use. Not part of the public API.
#[doc(hidden)]
pub mod __private {
    pub use inventory;
    pub use rupal_hook::{HookRegistry, ModuleName};
    pub use std::sync::OnceLock;
}
