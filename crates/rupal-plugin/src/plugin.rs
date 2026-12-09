//! Plugin types, registrations, definitions and derivatives.

use crate::error::PluginError;
use rupal_hook::{HookRegistry, ModuleName};
use rupal_service::ServiceContainer;
use std::borrow::{Borrow, Cow};
use std::collections::BTreeMap;
use std::fmt;

/// Drupal `PluginBase::DERIVATIVE_SEPARATOR`.
pub const DERIVATIVE_SEPARATOR: char = ':';

/// A plugin ID (`link`, `system_menu_block:main`).
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PluginId(Cow<'static, str>);

impl PluginId {
    /// A plugin ID from a static string.
    #[must_use]
    pub const fn from_static(id: &'static str) -> Self {
        Self(Cow::Borrowed(id))
    }

    /// The ID of a derivative: `base:derivative`.
    #[must_use]
    pub fn derivative(base: &str, derivative: &str) -> Self {
        Self(Cow::Owned(format!(
            "{base}{DERIVATIVE_SEPARATOR}{derivative}"
        )))
    }

    /// The ID.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The base plugin ID (the part before `:`).
    #[must_use]
    pub fn base_id(&self) -> &str {
        self.0
            .split_once(DERIVATIVE_SEPARATOR)
            .map_or(&*self.0, |(base, _)| base)
    }
}

impl Borrow<str> for PluginId {
    fn borrow(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for PluginId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&*self.0, f)
    }
}

impl fmt::Display for PluginId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// One Drupal plugin type as a Rust type (Drupal: a plugin manager and its
/// attribute class, for example `FieldFormatter`). Make it with
/// [`declare_plugin_type!`](crate::declare_plugin_type).
///
/// The type is also the `inventory` item: each plugin is one value of the
/// type that wraps a [`PluginRegistration`]. So each plugin type has its own
/// typed collection.
///
/// Do not implement this trait by hand.
pub trait PluginType: Sized + Sync + 'static + inventory::Collect {
    /// The plugin type ID, for example `field.formatter` (Drupal service
    /// `plugin.manager.field.formatter`). Metadata only.
    const ID: &'static str;

    /// The definition of one plugin (the fields of the PHP attribute class).
    /// Use `Cow<'static, str>` for text that a deriver changes.
    type Definition: Clone + fmt::Debug + Send + Sync + 'static;

    /// What `create_instance()` returns, boxed: usually a trait object
    /// (`dyn Formatter`).
    type Instance: ?Sized + 'static;

    /// What `create_instance()` takes (Drupal `$configuration`).
    type Configuration;

    /// The wrapped registration.
    fn registration(&self) -> &PluginRegistration<Self>;

    /// Calls the alter hook of the plugin type, if it has one (Drupal
    /// `alterInfo('field_formatter_info')`).
    fn alter(hooks: &HookRegistry, definitions: &mut Definitions<Self>);

    /// All compiled-in plugins, in a fixed order for the life of the process.
    #[doc(hidden)]
    fn __all() -> &'static [&'static Self];

    /// The index of this plugin type among all [`PluginTypeDefinition`]s.
    #[doc(hidden)]
    fn __slot() -> Option<usize>;
}

/// What a plugin's factory gets (Drupal `create($container, $configuration,
/// $plugin_id, $plugin_definition)`).
#[derive(Debug)]
pub struct CreateArgs<'a, P: PluginType> {
    /// The plugin ID (with the derivative part).
    pub plugin_id: &'a PluginId,
    /// The definition (after derivers and alter hooks).
    pub definition: &'a P::Definition,
    /// The configuration.
    pub configuration: P::Configuration,
    /// The services of the snapshot.
    pub services: &'a ServiceContainer,
}

/// Makes a plugin instance. `#[plugin]` generates it from [`CreatePlugin`].
pub type Factory<P> =
    for<'a> fn(CreateArgs<'a, P>) -> Result<Box<<P as PluginType>::Instance>, PluginError>;

/// The constructor of a plugin type. `#[plugin]` boxes the value as the
/// plugin type's instance.
pub trait CreatePlugin<P: PluginType>: Sized {
    /// Makes the plugin.
    ///
    /// # Errors
    ///
    /// Invalid configuration or a missing service.
    fn create(args: CreateArgs<'_, P>) -> Result<Self, PluginError>;
}

/// What a deriver gets (Drupal `DeriverInterface::getDerivativeDefinitions($base_plugin_definition)`).
#[derive(Debug)]
pub struct DeriveArgs<'a, P: PluginType> {
    /// The base plugin ID.
    pub base_id: &'static str,
    /// The base definition.
    pub base: &'a P::Definition,
    /// The services of the snapshot: config and content come from them.
    pub services: &'a ServiceContainer,
}

/// One derivative definition.
#[derive(Debug, Clone)]
pub struct Derivative<P: PluginType> {
    /// The derivative ID (the part after `:`).
    pub id: String,
    /// The definition, usually a changed copy of the base definition.
    pub definition: P::Definition,
}

/// Returns the derivatives of a base plugin at runtime (Drupal `deriver:`).
pub type Deriver<P> = for<'a> fn(DeriveArgs<'a, P>) -> Result<Vec<Derivative<P>>, PluginError>;

/// One plugin of type `P`, as `#[plugin]` registers it.
pub struct PluginRegistration<P: PluginType> {
    /// The module that provides the plugin (Drupal `provider`).
    pub module: ModuleName,
    /// The plugin ID (the base ID if the plugin has a deriver).
    pub id: &'static str,
    /// The Rust type, `module_path::Type`.
    pub identifier: &'static str,
    /// The static definition.
    pub definition: P::Definition,
    /// The factory.
    pub create: Factory<P>,
    /// The deriver.
    pub deriver: Option<Deriver<P>>,
}

impl<P: PluginType> PluginRegistration<P> {
    /// Makes a registration. `#[plugin]` calls this in a `static`.
    pub const fn new(
        module: ModuleName,
        id: &'static str,
        identifier: &'static str,
        definition: P::Definition,
        create: Factory<P>,
        deriver: Option<Deriver<P>>,
    ) -> Self {
        Self {
            module,
            id,
            identifier,
            definition,
            create,
            deriver,
        }
    }
}

impl<P: PluginType> fmt::Debug for PluginRegistration<P> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PluginRegistration")
            .field("plugin_type", &P::ID)
            .field("module", &self.module)
            .field("id", &self.id)
            .field("identifier", &self.identifier)
            .field("definition", &self.definition)
            .field("deriver", &self.deriver.is_some())
            .finish_non_exhaustive()
    }
}

/// One plugin definition as the manager returns it.
pub struct PluginDefinition<P: PluginType> {
    pub(crate) id: PluginId,
    /// Index of the registration in [`PluginType::__all`].
    pub(crate) base: u32,
    /// The module that provides the plugin.
    pub provider: ModuleName,
    /// The definition data. Alter hooks can change it.
    pub definition: P::Definition,
}

impl<P: PluginType> PluginDefinition<P> {
    /// The plugin ID.
    #[must_use]
    pub fn id(&self) -> &PluginId {
        &self.id
    }

    /// The registration that makes instances of this plugin.
    #[must_use]
    pub fn registration(&self) -> Option<&'static PluginRegistration<P>> {
        P::__all()
            .get(self.base as usize)
            .map(|item| item.registration())
    }
}

impl<P: PluginType> Clone for PluginDefinition<P> {
    fn clone(&self) -> Self {
        Self {
            id: self.id.clone(),
            base: self.base,
            provider: self.provider,
            definition: self.definition.clone(),
        }
    }
}

impl<P: PluginType> fmt::Debug for PluginDefinition<P> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PluginDefinition")
            .field("id", &self.id)
            .field("provider", &self.provider)
            .field("definition", &self.definition)
            .finish()
    }
}

/// All definitions of a plugin type, sorted by plugin ID.
pub type Definitions<P> = BTreeMap<PluginId, PluginDefinition<P>>;

/// The data of one registration that the registry needs.
#[derive(Debug, Clone, Copy)]
pub struct RegistrationMeta {
    /// The module.
    pub module: ModuleName,
    /// The plugin ID.
    pub id: &'static str,
    /// `module_path::Type`.
    pub identifier: &'static str,
}

/// A plugin type that is compiled into the binary.
/// [`declare_plugin_type!`](crate::declare_plugin_type) submits one for each.
#[derive(Debug)]
pub struct PluginTypeDefinition {
    /// The plugin type ID.
    pub id: &'static str,
    /// The registrations, in the order of [`PluginType::__all`].
    pub registrations: fn() -> Vec<RegistrationMeta>,
}

inventory::collect!(PluginTypeDefinition);

/// All plugin type definitions, sorted by ID.
pub(crate) fn plugin_types() -> &'static [&'static PluginTypeDefinition] {
    static ALL: std::sync::OnceLock<Vec<&'static PluginTypeDefinition>> =
        std::sync::OnceLock::new();
    ALL.get_or_init(|| {
        let mut all: Vec<_> = inventory::iter::<PluginTypeDefinition>
            .into_iter()
            .collect();
        all.sort_by_key(|d| d.id);
        all
    })
}

#[doc(hidden)]
#[must_use]
pub fn __slot_of(id: &str) -> Option<usize> {
    plugin_types().iter().position(|d| d.id == id)
}

#[doc(hidden)]
#[must_use]
pub fn __collect_all<P: PluginType>() -> Vec<&'static P> {
    let mut all: Vec<&'static P> = inventory::iter::<P>.into_iter().collect();
    all.sort_by_key(|p| (p.registration().id, p.registration().identifier));
    all
}

#[doc(hidden)]
#[must_use]
pub fn __registration_metas<P: PluginType>() -> Vec<RegistrationMeta> {
    P::__all()
        .iter()
        .map(|item| {
            let r = item.registration();
            RegistrationMeta {
                module: r.module,
                id: r.id,
                identifier: r.identifier,
            }
        })
        .collect()
}

/// All compiled-in registrations of `P`, enabled or not (for build-time
/// metadata such as field storage columns). Code that runs for a site uses
/// the [`PluginManager`](crate::PluginManager) of its snapshot instead.
pub fn compiled_in<P: PluginType>() -> impl Iterator<Item = &'static PluginRegistration<P>> {
    P::__all().iter().map(|item| item.registration())
}

/// Declares a plugin type.
///
/// ```
/// use std::borrow::Cow;
///
/// /// The instance interface (Drupal `BlockPluginInterface`).
/// pub trait BlockPlugin {
///     fn build(&self) -> String;
/// }
///
/// /// The definition (Drupal attribute class `Block`).
/// #[derive(Debug, Clone)]
/// pub struct BlockDefinition {
///     pub admin_label: Cow<'static, str>,
///     pub category: Cow<'static, str>,
/// }
///
/// rupal_plugin::declare_plugin_type! {
///     /// `plugin.manager.block`
///     pub struct Block: "block" {
///         definition = BlockDefinition;
///         instance = dyn BlockPlugin;
///         configuration = ();
///     }
/// }
/// ```
///
/// Add `alter = HookType;` to call an alter hook on the definitions (Drupal
/// `alterInfo()`); its context must be `Definitions<Block>`.
#[macro_export]
macro_rules! declare_plugin_type {
    (
        $(#[$meta:meta])*
        $vis:vis struct $ty:ident : $id:literal {
            definition = $def:ty;
            instance = $inst:ty;
            configuration = $conf:ty;
            $(alter = $alter:ty;)?
        }
    ) => {
        $(#[$meta])*
        #[derive(Debug)]
        $vis struct $ty(pub $crate::PluginRegistration<$ty>);

        impl $crate::PluginType for $ty {
            const ID: &'static str = $id;
            type Definition = $def;
            type Instance = $inst;
            type Configuration = $conf;

            fn registration(&self) -> &$crate::PluginRegistration<Self> {
                &self.0
            }

            fn alter(
                hooks: &$crate::__private::HookRegistry,
                definitions: &mut $crate::Definitions<Self>,
            ) {
                let _ = (&hooks, &definitions);
                $(hooks.invoke_all::<$alter>(definitions);)?
            }

            fn __all() -> &'static [&'static Self] {
                static ALL: $crate::__private::OnceLock<::std::vec::Vec<&'static $ty>> =
                    $crate::__private::OnceLock::new();
                ALL.get_or_init($crate::__collect_all::<$ty>)
            }

            fn __slot() -> ::core::option::Option<usize> {
                static SLOT: $crate::__private::OnceLock<::core::option::Option<usize>> =
                    $crate::__private::OnceLock::new();
                *SLOT.get_or_init(|| $crate::__slot_of($id))
            }
        }

        $crate::__private::inventory::collect!($ty);

        $crate::__private::inventory::submit! {
            $crate::PluginTypeDefinition {
                id: $id,
                registrations: $crate::__registration_metas::<$ty>,
            }
        }
    };
}
