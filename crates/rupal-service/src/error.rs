//! Errors of the service registry and container.

/// An error when the registry is built (a module install fails with it).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ServiceRegistryError {
    /// Two service types use the same Drupal service ID.
    #[error("two service types declare the service ID {0:?}")]
    DuplicateServiceId(&'static str),
    /// Two enabled modules define the same service and neither replaces it,
    /// or one module replaces it twice.
    #[error(
        "service {service:?} is defined by {providers:?}: keep one definition, or mark the later one with `#[service(.., replace)]`"
    )]
    AmbiguousDefinition {
        /// The service ID.
        service: &'static str,
        /// The identifiers of the competing providers.
        providers: Vec<&'static str>,
    },
    /// A collection has more items than a `u32` index can hold.
    #[error("service {0:?} has too many providers")]
    TooManyProviders(&'static str),
}

/// An error when a service is fetched.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ServiceError {
    /// No enabled module defines the service (Drupal `ServiceNotFoundException`).
    #[error("service {0:?} is not defined by an enabled module")]
    NotProvided(&'static str),
    /// The constructors need each other (Drupal `ServiceCircularReferenceException`).
    #[error("circular reference: {}", .0.join(" -> "))]
    Circular(Vec<&'static str>),
    /// A synthetic service was set twice, or after it was made.
    #[error("service {0:?} is already set or made")]
    AlreadySet(&'static str),
    /// A constructor failed.
    #[error("service {service:?} could not be created: {message}")]
    Construct {
        /// The service ID.
        service: &'static str,
        /// The error of the constructor.
        message: String,
    },
}
