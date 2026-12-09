//! Rupal proc-macros. Use them through the crates that re-export them
//! (`rupal_hook::hook`, `rupal_service::service`, `rupal_plugin::plugin`) or
//! through the facade (`rupal::hook::hook`, ...), not directly.
//!
//! The emitted code names the Rupal crate by the path that exists in the
//! calling crate: `::rupal_hook` if it depends on `rupal-hook`, else
//! `::rupal::hook` if it depends on the facade (see `paths.rs`).

mod hook;
mod paths;
mod plugin;
mod service;

use proc_macro::TokenStream;
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::LitStr;

/// Registers a function as an implementation of a hook.
///
/// ```ignore
/// #[hook(FormAlter)]
/// fn form_alter(args: &mut FormAlterArgs<'_>) { ... }
///
/// #[hook(FormAlter, order = first)]
/// #[hook(FormAlter, order = last)]
/// #[hook(FormAlter, order = before(node, "user::hooks::form_alter"))]
/// #[hook(FormAlter, order = after(node))]
/// #[hook(FormAlter, module = "other_module")]
/// ```
///
/// The first argument is the hook type (made with `rupal_hook::declare_hook!`).
/// `before(...)` and `after(...)` take module names (identifiers) and
/// implementation identifiers (string literals, `module_path::function`).
///
/// The module name comes from `crate::__RUPAL_MODULE`, which
/// `rupal_hook::module!("name")` defines. `module = "name"` overrides it.
#[proc_macro_attribute]
pub fn hook(attr: TokenStream, item: TokenStream) -> TokenStream {
    hook::hook(attr, item)
}

/// Registers a function as the constructor or a decorator of a service.
///
/// ```ignore
/// #[service(TimeService)]                          // defines `datetime.time`
/// fn time(stack: Inject<RequestStackService>) -> SystemTime { ... }
///
/// #[service(TimeService, replace)]                 // replaces another module's definition
/// #[service(TimeService, decorates)]               // Drupal `decorates: datetime.time`
/// #[service(TimeService, decorates, priority = 5)] // `decoration_priority: 5`
/// #[service(TimeService, module = "core")]         // provider other than the crate's module
/// ```
///
/// The first argument is the service type (made with
/// `rupal_service::declare_service!`). Each parameter is fetched from the
/// container: `Inject<S>` for a dependency, `Option<Inject<S>>` for an
/// optional one (`@?id`). A decorator gets the inner service first, as
/// `Arc<Target>`. The function returns the implementation `T`,
/// `Result<T, E>` (`ServiceError: From<E>`) or `Arc<T>`; the macro coerces it
/// to `Arc<Target>`.
#[proc_macro_attribute]
pub fn service(attr: TokenStream, item: TokenStream) -> TokenStream {
    service::service(attr, item)
}

/// Registers a type as a plugin (Drupal plugin attributes such as
/// `#[FieldFormatter(id: "link", ...)]`).
///
/// ```ignore
/// #[plugin(FieldFormatter, id = "link", definition = FieldFormatterDefinition {
///     label: Cow::Borrowed("Link"),
///     field_types: &["link"],
///     ..FieldFormatterDefinition::DEFAULT
/// })]
/// pub struct LinkFormatter { ... }
///
/// #[plugin(Block, id = "system_menu_block", definition = ..., deriver = menu_derivatives)]
/// #[plugin(FieldType, id = "x", definition = ..., module = "core")]
/// ```
///
/// The first argument is the plugin type (made with
/// `rupal_plugin::declare_plugin_type!`). `definition` is a constant
/// expression of the plugin type's definition struct. The type must
/// implement `rupal_plugin::CreatePlugin<PluginType>` and the plugin type's
/// instance trait. `deriver` names a function
/// `fn(DeriveArgs<'_, P>) -> Result<Vec<Derivative<P>>, PluginError>`.
#[proc_macro_attribute]
pub fn plugin(attr: TokenStream, item: TokenStream) -> TokenStream {
    plugin::plugin(attr, item)
}

/// The module of a registered item: `crate::__RUPAL_MODULE`, or the
/// `module = "name"` override checked at compile time.
pub(crate) fn module_expr(module_name_type: &TokenStream2, name: Option<&LitStr>) -> TokenStream2 {
    match name {
        Some(name) => quote! {
            {
                #[allow(clippy::panic)]
                const MODULE: #module_name_type = match <#module_name_type>::from_static(#name) {
                    ::core::result::Result::Ok(name) => name,
                    ::core::result::Result::Err(()) => ::core::panic!("invalid module name"),
                };
                MODULE
            }
        },
        None => quote!(crate::__RUPAL_MODULE),
    }
}
