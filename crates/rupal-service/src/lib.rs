//! Rupal service container (Drupal `*.services.yml`, `ContainerBuilder`,
//! `decorates:`, `ServiceProvider::alter()`).
//!
//! Same pattern
//! as hooks:
//!
//! - each service is one Rust type, made with [`declare_service!`]. Code looks
//!   services up by type (`container.get::<TimeService>()`), never by string.
//!   The Drupal service ID stays as metadata ([`Service::ID`]);
//! - each provider (definition or decorator) is an `inventory` item of that
//!   type and carries its module;
//! - [`ServiceRegistry`] resolves, for the enabled modules, which definition
//!   makes the service and which decorators wrap it (`u32` indices);
//! - [`ServiceContainer`] makes each service on first use and keeps it for the
//!   life of its registry snapshot.
//!
//! ```
//! use rupal_service::{Inject, ServiceContainer, ServiceError, service};
//! use std::sync::Arc;
//!
//! rupal_hook::module!("my_module");
//!
//! pub trait Greeter: Send + Sync {
//!     fn greet(&self) -> String;
//! }
//!
//! rupal_service::declare_service! {
//!     /// `my_module.greeter`
//!     pub struct GreeterService: "my_module.greeter" => dyn Greeter;
//! }
//!
//! struct Hello;
//! impl Greeter for Hello {
//!     fn greet(&self) -> String { "hello".into() }
//! }
//!
//! #[service(GreeterService)]
//! fn greeter() -> Hello {
//!     Hello
//! }
//!
//! // A decorator (Drupal `decorates: my_module.greeter`).
//! struct Loud(Arc<dyn Greeter>);
//! impl Greeter for Loud {
//!     fn greet(&self) -> String { self.0.greet().to_uppercase() }
//! }
//!
//! #[service(GreeterService, decorates)]
//! fn loud(inner: Arc<dyn Greeter>) -> Loud {
//!     Loud(inner)
//! }
//!
//! fn main() -> Result<(), ServiceError> {
//!     let container = ServiceContainer::build(&[__RUPAL_MODULE]).unwrap();
//!     assert_eq!(container.get::<GreeterService>()?.greet(), "HELLO");
//!     Ok(())
//! }
//! ```

// The proc macros emit `::rupal_service::...` paths; this makes them work
// inside this crate's own tests and doc tests too.
extern crate self as rupal_service;

mod container;
mod error;
mod service;

pub use container::{FromContainer, Inject, ServiceContainer, ServiceRegistry};
pub use error::{ServiceError, ServiceRegistryError};
pub use rupal_macros::service;
#[doc(hidden)]
pub use service::{__collect_all, __provider_metas, __slot_of};
pub use service::{
    Constructor, DecoratorFn, Instance, ProviderKind, ProviderMeta, ProviderRole, Service,
    ServiceDefinition, ServiceProvider,
};

/// Items that the macros use. Not part of the public API.
#[doc(hidden)]
pub mod __private {
    pub use inventory;
    pub use rupal_hook::ModuleName;
    pub use std::sync::OnceLock;
}
