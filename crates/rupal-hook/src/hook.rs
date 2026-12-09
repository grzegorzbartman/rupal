//! Typed hooks.

use crate::module::ModuleName;
use crate::order::Order;
use std::fmt;

/// One Drupal hook as a Rust type. Make it with [`declare_hook!`](crate::declare_hook).
///
/// The type is also the `inventory` item for the hook: each implementation is
/// one value of the type that wraps a [`HookImplementation`]. So each hook has
/// its own typed collection, and dispatch needs no downcast.
///
/// Do not implement this trait by hand. The hidden methods must agree with the
/// `inventory` collection and the [`HookDefinition`] that the macro submits.
pub trait Hook: Sized + Sync + 'static + inventory::Collect {
    /// The Drupal hook name without the `hook_` prefix, for example `form_alter`.
    const NAME: &'static str;

    /// What each implementation receives as `&mut`. For an alter hook this is
    /// the data to alter. For an info hook this can be a collector.
    type Context<'a>;

    /// What each implementation returns. Use `()` for most hooks.
    type Output;

    /// The function pointer type of an implementation:
    /// `for<'a, 'b> fn(&'b mut Self::Context<'a>) -> Self::Output`, written
    /// with the concrete context type. (A fn pointer type that contains the
    /// projection `Self::Context<'a>` under `for<'a>` does not accept a fn
    /// item: rustc does not normalize the projection under the binder.)
    type Callback: Copy + Send + Sync + 'static;

    /// Calls one implementation.
    fn call(callback: Self::Callback, context: &mut Self::Context<'_>) -> Self::Output;

    /// The wrapped implementation.
    fn implementation(&self) -> &HookImplementation<Self>;

    /// All implementations that are compiled into the binary, in a fixed order
    /// for the life of the process. Registries store indices into this slice.
    #[doc(hidden)]
    fn __all() -> &'static [&'static Self];

    /// The index of this hook among all [`HookDefinition`]s.
    #[doc(hidden)]
    fn __slot() -> Option<usize>;
}

/// The callback type of an implementation of hook `H`.
pub type HookCallback<H> = <H as Hook>::Callback;

/// One implementation of hook `H`: a function of a module.
pub struct HookImplementation<H: Hook> {
    /// The module that implements the hook.
    pub module: ModuleName,
    /// A unique ID, `module_path::function`. `ReorderHook` and `RemoveHook`
    /// rules use it (Drupal uses `Class::method`).
    pub identifier: &'static str,
    /// The ordering rule that the implementation declares (Drupal `#[Hook(order: ...)]`).
    pub order: Option<Order>,
    /// The function.
    pub callback: HookCallback<H>,
}

impl<H: Hook> HookImplementation<H> {
    /// Makes an implementation. The `#[hook]` macro calls this in a `static`.
    pub const fn new(
        module: ModuleName,
        identifier: &'static str,
        order: Option<Order>,
        callback: HookCallback<H>,
    ) -> Self {
        Self {
            module,
            identifier,
            order,
            callback,
        }
    }
}

impl<H: Hook> fmt::Debug for HookImplementation<H> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HookImplementation")
            .field("hook", &H::NAME)
            .field("module", &self.module)
            .field("identifier", &self.identifier)
            .field("order", &self.order)
            .finish_non_exhaustive()
    }
}

/// The data of one implementation that the ordering algorithm needs.
#[derive(Debug, Clone, Copy)]
pub struct ImplementationMeta {
    /// The module.
    pub module: ModuleName,
    /// The unique ID (`module_path::function`).
    pub identifier: &'static str,
    /// The declared ordering rule.
    pub order: Option<&'static Order>,
}

/// A hook that is compiled into the binary. [`declare_hook!`](crate::declare_hook)
/// submits one for each hook type, so the registry can order the
/// implementations of all hooks without knowing their types.
#[derive(Debug)]
pub struct HookDefinition {
    /// The Drupal hook name.
    pub name: &'static str,
    /// Returns the metadata of all implementations, in the order of [`Hook::__all`].
    pub implementations: fn() -> Vec<ImplementationMeta>,
}

inventory::collect!(HookDefinition);

/// The metadata of all implementations of `H`, in the order of [`Hook::__all`].
#[doc(hidden)]
#[must_use]
pub fn implementation_metas<H: Hook>() -> Vec<ImplementationMeta> {
    H::__all()
        .iter()
        .map(|item| {
            let imp = item.implementation();
            ImplementationMeta {
                module: imp.module,
                identifier: imp.identifier,
                order: imp.order.as_ref(),
            }
        })
        .collect()
}

/// The implementations of `H` registered under `module`
/// (`#[hook(H, module = "...")]`), in identifier order, whether or not a
/// registry snapshot enables that module. The modules without a Rupal crate
/// (`path`, `field`, ...) register their hooks this way in another crate;
/// `Kernel::boot_available` leaves them out of every snapshot, so their
/// callers check the site's module list themselves.
pub fn implementations_of<H: Hook>(
    module: &str,
) -> impl Iterator<Item = &'static HookImplementation<H>> + '_ {
    H::__all()
        .iter()
        .map(|item| item.implementation())
        .filter(move |imp| imp.module.as_str() == module)
}

/// All hook definitions, in a fixed order for the life of the process.
pub(crate) fn definitions() -> &'static [&'static HookDefinition] {
    static ALL: std::sync::OnceLock<Vec<&'static HookDefinition>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| {
        let mut all: Vec<_> = inventory::iter::<HookDefinition>.into_iter().collect();
        all.sort_by_key(|d| d.name);
        all
    })
}

/// Finds the slot of a hook definition by name. The macro-generated
/// [`Hook::__slot`] caches the result.
#[doc(hidden)]
#[must_use]
pub fn __slot_of(name: &str) -> Option<usize> {
    definitions().iter().position(|d| d.name == name)
}

/// All compiled-in implementations of `H` in a stable order. The order sorts by
/// identifier, so it does not depend on the linker.
#[doc(hidden)]
#[must_use]
pub fn __collect_all<H: Hook>() -> Vec<&'static H> {
    let mut all: Vec<&'static H> = inventory::iter::<H>.into_iter().collect();
    all.sort_by_key(|h| h.implementation().identifier);
    all
}

/// Declares a hook type.
///
/// ```
/// pub struct Node {
///     pub title: String,
/// }
///
/// rupal_hook::declare_hook! {
///     /// `hook_node_presave()`.
///     pub struct NodePresave: "node_presave" {
///         context<'a> = Node;
///         output = ();
///     }
/// }
///
/// // A context with a lifetime borrows data from the caller.
/// pub struct FormAlterArgs<'a> {
///     pub form: &'a mut Vec<String>,
///     pub form_id: &'a str,
/// }
///
/// rupal_hook::declare_hook! {
///     /// `hook_form_alter()`.
///     pub struct FormAlter: "form_alter" {
///         context<'a> = FormAlterArgs<'a>;
///         output = ();
///     }
/// }
/// ```
#[macro_export]
macro_rules! declare_hook {
    (
        $(#[$meta:meta])*
        $vis:vis struct $ty:ident : $name:literal {
            context<$lt:lifetime> = $ctx:ty;
            output = $out:ty;
        }
    ) => {
        $(#[$meta])*
        #[derive(Debug)]
        $vis struct $ty(pub $crate::HookImplementation<$ty>);

        impl $crate::Hook for $ty {
            const NAME: &'static str = $name;
            type Context<$lt> = $ctx;
            type Output = $out;
            type Callback = for<$lt, 'b> fn(&'b mut $ctx) -> $out;

            #[inline]
            fn call(callback: Self::Callback, context: &mut Self::Context<'_>) -> Self::Output {
                callback(context)
            }

            fn implementation(&self) -> &$crate::HookImplementation<Self> {
                &self.0
            }

            fn __all() -> &'static [&'static Self] {
                static ALL: $crate::__private::OnceLock<::std::vec::Vec<&'static $ty>> =
                    $crate::__private::OnceLock::new();
                ALL.get_or_init($crate::__collect_all::<$ty>)
            }

            fn __slot() -> ::core::option::Option<usize> {
                static SLOT: $crate::__private::OnceLock<::core::option::Option<usize>> =
                    $crate::__private::OnceLock::new();
                *SLOT.get_or_init(|| $crate::__slot_of($name))
            }
        }

        $crate::__private::inventory::collect!($ty);

        $crate::__private::inventory::submit! {
            $crate::HookDefinition {
                name: $name,
                implementations: $crate::__implementation_metas::<$ty>,
            }
        }
    };
}

#[doc(hidden)]
pub use implementation_metas as __implementation_metas;
