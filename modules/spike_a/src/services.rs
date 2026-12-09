//! Test services: `spike_a.greeter` (decorated by `spike_b`, replaced
//! by `spike_c`), `spike_a.names` (read by the deriver of `spike_b`) and a
//! dependency cycle.

use rupal_service::{Inject, ServiceError, declare_service, service};
use std::sync::Arc;

/// The interface of `spike_a.greeter`.
pub trait Greeter: Send + Sync {
    /// A greeting.
    fn greet(&self) -> String;
}

declare_service! {
    /// `spike_a.greeter`
    pub struct GreeterService: "spike_a.greeter" => dyn Greeter;
}

/// The interface of `spike_a.names`: data that a deriver reads (in Drupal:
/// config or content).
pub trait Names: Send + Sync {
    /// The names.
    fn names(&self) -> Vec<String>;
}

declare_service! {
    /// `spike_a.names`
    pub struct NamesService: "spike_a.names" => dyn Names;
}

/// The default greeter of `spike_a`.
#[allow(missing_debug_implementations)]
pub struct Hello {
    names: Arc<dyn Names>,
}

impl Greeter for Hello {
    fn greet(&self) -> String {
        format!("hello {}", self.names.names().join(" and "))
    }
}

/// `spike_a.greeter` with a dependency (`arguments: ['@spike_a.names']`).
#[service(GreeterService)]
fn greeter(names: Inject<NamesService>) -> Hello {
    Hello { names: names.0 }
}

struct FixedNames;

impl Names for FixedNames {
    fn names(&self) -> Vec<String> {
        vec!["one".to_owned(), "two".to_owned()]
    }
}

#[service(NamesService)]
fn names() -> Arc<FixedNames> {
    Arc::new(FixedNames)
}

/// A marker service whose constructor needs `CycleB`.
pub trait Marker: Send + Sync {}

struct Unit;
impl Marker for Unit {}

declare_service! {
    /// `spike_a.cycle_a`
    pub struct CycleA: "spike_a.cycle_a" => dyn Marker;
}

declare_service! {
    /// `spike_a.cycle_b`
    pub struct CycleB: "spike_a.cycle_b" => dyn Marker;
}

#[service(CycleA)]
fn cycle_a(_b: Inject<CycleB>) -> Unit {
    Unit
}

#[service(CycleB)]
fn cycle_b(_a: Inject<CycleA>) -> Result<Unit, ServiceError> {
    Ok(Unit)
}
