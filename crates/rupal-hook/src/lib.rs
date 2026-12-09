//! Rupal hook system (Drupal `Drupal\Core\Hook`).
//!
//! all modules are compiled into the binary. Each hook
//! implementation registers itself with [`inventory`] and carries the name of
//! its module. A [`HookRegistry`] is built from the list of enabled modules
//! and holds, for each hook, the ordered list of implementations to call.
//!
//! # Typed hooks
//!
//! Each Drupal hook is one Rust type, made with [`declare_hook!`]. The type
//! fixes the context that implementations receive and the value that they
//! return. A typo in a hook name or a wrong signature is a compile error.
//!
//! ```
//! rupal_hook::module!("my_module");
//!
//! pub struct PageTitle {
//!     pub parts: Vec<String>,
//! }
//!
//! rupal_hook::declare_hook! {
//!     /// `hook_page_title_alter()`.
//!     pub struct PageTitleAlter: "page_title_alter" {
//!         context<'a> = PageTitle;
//!         output = ();
//!     }
//! }
//!
//! #[rupal_hook::hook(PageTitleAlter)]
//! fn page_title_alter(title: &mut PageTitle) {
//!     title.parts.push("my_module".to_owned());
//! }
//!
//! fn main() {
//!     let registry = rupal_hook::HookRegistry::build(&[__RUPAL_MODULE]).unwrap();
//!     let mut title = PageTitle { parts: vec![] };
//!     registry.invoke_all::<PageTitleAlter>(&mut title);
//!     assert_eq!(title.parts, ["my_module"]);
//! }
//! ```
//!
//! # No `Any`
//!
//! The registry never stores type-erased callbacks. Each hook type has its
//! own `inventory` collection (the hook type *is* the collected item). The
//! registry stores only indices into that collection. Dispatch reads the
//! typed callbacks from the collection with the indices.

// `#[hook]` emits `::rupal_hook::...` paths; this makes them work inside
// this crate's own tests and doc tests too.
extern crate self as rupal_hook;

mod hook;
mod module;
mod order;
mod registry;

#[doc(hidden)]
pub use hook::{__collect_all, __implementation_metas, __slot_of};
pub use hook::{
    Hook, HookCallback, HookDefinition, HookImplementation, ImplementationMeta, implementations_of,
};
pub use module::{
    InvalidModuleName, ModuleFilter, ModuleInfo, ModuleName, all_modules, find_module,
    is_machine_name,
};
pub use order::{HookRule, Order, RuleAction, order_implementations};
pub use registry::{HookRegistry, HookRegistryError};
pub use rupal_macros::hook;

/// Items that the macros use. Not part of the public API.
#[doc(hidden)]
pub mod __private {
    pub use inventory;
    pub use std::sync::OnceLock;
}
