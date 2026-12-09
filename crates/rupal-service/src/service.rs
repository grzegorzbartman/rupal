//! Typed services and their providers.

use crate::container::ServiceContainer;
use crate::error::ServiceError;
use rupal_hook::ModuleName;
use std::fmt;
use std::sync::Arc;

/// One Drupal service as a Rust type. Make it with
/// [`declare_service!`](crate::declare_service).
///
/// The type is the lookup key (`container.get::<TimeService>()`), and also
/// the `inventory` item: each provider of the service (a definition or a
/// decorator) is one value of the type. So each service has its own typed
/// collection, as each hook has.
///
/// Do not implement this trait by hand.
pub trait Service: Sized + Sync + 'static + inventory::Collect {
    /// The Drupal service ID, for example `datetime.time`. Metadata only:
    /// Rust code looks services up by type.
    const ID: &'static str;

    /// What the container hands out, behind an [`Arc`]: usually a trait
    /// object (`dyn TimeInterface`), so that a decorator or a replacement
    /// can change the implementation.
    type Target: ?Sized + Send + Sync + 'static;

    /// The wrapped provider.
    fn provider(&self) -> &ServiceProvider<Self>;

    /// All compiled-in providers, in a fixed order for the life of the process.
    #[doc(hidden)]
    fn __all() -> &'static [&'static Self];

    /// The index of this service among all [`ServiceDefinition`]s.
    #[doc(hidden)]
    fn __slot() -> Option<usize>;
}

/// A shared service instance.
pub type Instance<S> = Arc<<S as Service>::Target>;

/// Makes the service (Drupal: `class` and `arguments` in `*.services.yml`).
pub type Constructor<S> = fn(&ServiceContainer) -> Result<Instance<S>, ServiceError>;

/// Wraps the service (Drupal: `decorates:`). The second argument is the
/// inner service (Drupal `@<id>.inner`).
pub type DecoratorFn<S> = fn(&ServiceContainer, Instance<S>) -> Result<Instance<S>, ServiceError>;

/// What a provider does.
pub enum ProviderKind<S: Service> {
    /// Defines the service.
    Define {
        /// True to replace the definition of another module (Drupal: a later
        /// module defines the same service ID, or `ServiceProvider::alter()`
        /// changes the class).
        replace: bool,
        /// The constructor.
        create: Constructor<S>,
    },
    /// Decorates the service.
    Decorate {
        /// Drupal `decoration_priority`: higher priorities wrap first (closer
        /// to the inner service).
        priority: i32,
        /// The decorator.
        create: DecoratorFn<S>,
    },
}

impl<S: Service> fmt::Debug for ProviderKind<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Define { replace, .. } => f
                .debug_struct("Define")
                .field("replace", replace)
                .finish_non_exhaustive(),
            Self::Decorate { priority, .. } => f
                .debug_struct("Decorate")
                .field("priority", priority)
                .finish_non_exhaustive(),
        }
    }
}

/// One provider of service `S`: a definition or a decorator of a module.
pub struct ServiceProvider<S: Service> {
    /// The module (or [`ModuleName::CORE`]).
    pub module: ModuleName,
    /// A unique ID, `module_path::function`.
    pub identifier: &'static str,
    /// Definition or decorator.
    pub kind: ProviderKind<S>,
}

impl<S: Service> ServiceProvider<S> {
    /// A definition. The `#[service]` macro calls this in a `static`.
    pub const fn define(
        module: ModuleName,
        identifier: &'static str,
        replace: bool,
        create: Constructor<S>,
    ) -> Self {
        Self {
            module,
            identifier,
            kind: ProviderKind::Define { replace, create },
        }
    }

    /// A decorator. The `#[service(.., decorates)]` macro calls this in a `static`.
    pub const fn decorate(
        module: ModuleName,
        identifier: &'static str,
        priority: i32,
        create: DecoratorFn<S>,
    ) -> Self {
        Self {
            module,
            identifier,
            kind: ProviderKind::Decorate { priority, create },
        }
    }

    /// The role of the provider, without the function.
    #[must_use]
    pub fn role(&self) -> ProviderRole {
        match self.kind {
            ProviderKind::Define { replace, .. } => ProviderRole::Define { replace },
            ProviderKind::Decorate { priority, .. } => ProviderRole::Decorate { priority },
        }
    }
}

impl<S: Service> fmt::Debug for ServiceProvider<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ServiceProvider")
            .field("service", &S::ID)
            .field("module", &self.module)
            .field("identifier", &self.identifier)
            .field("role", &self.role())
            .finish_non_exhaustive()
    }
}

/// The role of a provider (for the registry and for debug output).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProviderRole {
    /// A definition.
    Define {
        /// Replaces the definition of an earlier module.
        replace: bool,
    },
    /// A decorator.
    Decorate {
        /// `decoration_priority`.
        priority: i32,
    },
}

/// The data of one provider that the registry needs.
#[derive(Debug, Clone, Copy)]
pub struct ProviderMeta {
    /// The module.
    pub module: ModuleName,
    /// `module_path::function`.
    pub identifier: &'static str,
    /// Definition or decorator.
    pub role: ProviderRole,
}

/// A service that is compiled into the binary.
/// [`declare_service!`](crate::declare_service) submits one for each service
/// type, so the registry can resolve all services without their types.
#[derive(Debug)]
pub struct ServiceDefinition {
    /// The Drupal service ID.
    pub id: &'static str,
    /// The Rust type that declares it (`std::any::type_name`), for debug output.
    pub type_name: fn() -> &'static str,
    /// The providers, in the order of [`Service::__all`].
    pub providers: fn() -> Vec<ProviderMeta>,
}

inventory::collect!(ServiceDefinition);

/// All service definitions, sorted by ID.
pub(crate) fn definitions() -> &'static [&'static ServiceDefinition] {
    static ALL: std::sync::OnceLock<Vec<&'static ServiceDefinition>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| {
        let mut all: Vec<_> = inventory::iter::<ServiceDefinition>.into_iter().collect();
        all.sort_by_key(|d| d.id);
        all
    })
}

#[doc(hidden)]
#[must_use]
pub fn __slot_of(id: &str) -> Option<usize> {
    definitions().iter().position(|d| d.id == id)
}

#[doc(hidden)]
#[must_use]
pub fn __collect_all<S: Service>() -> Vec<&'static S> {
    let mut all: Vec<&'static S> = inventory::iter::<S>.into_iter().collect();
    all.sort_by_key(|s| s.provider().identifier);
    all
}

#[doc(hidden)]
#[must_use]
pub fn __provider_metas<S: Service>() -> Vec<ProviderMeta> {
    S::__all()
        .iter()
        .map(|item| {
            let p = item.provider();
            ProviderMeta {
                module: p.module,
                identifier: p.identifier,
                role: p.role(),
            }
        })
        .collect()
}

/// Declares a service type.
///
/// ```
/// pub trait TimeInterface: Send + Sync {
///     fn request_time(&self) -> i64;
/// }
///
/// rupal_service::declare_service! {
///     /// `datetime.time`
///     pub struct TimeService: "datetime.time" => dyn TimeInterface;
/// }
/// ```
///
/// The ID string is the Drupal service ID (metadata). The type after `=>` is
/// what the container hands out (`Arc<dyn TimeInterface>`).
#[macro_export]
macro_rules! declare_service {
    (
        $(#[$meta:meta])*
        $vis:vis struct $ty:ident : $id:literal => $target:ty;
    ) => {
        $(#[$meta])*
        #[derive(Debug)]
        $vis struct $ty(pub $crate::ServiceProvider<$ty>);

        impl $crate::Service for $ty {
            const ID: &'static str = $id;
            type Target = $target;

            fn provider(&self) -> &$crate::ServiceProvider<Self> {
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
                *SLOT.get_or_init(|| $crate::__slot_of($id))
            }
        }

        $crate::__private::inventory::collect!($ty);

        $crate::__private::inventory::submit! {
            $crate::ServiceDefinition {
                id: $id,
                type_name: ::core::any::type_name::<$ty>,
                providers: $crate::__provider_metas::<$ty>,
            }
        }
    };
}
