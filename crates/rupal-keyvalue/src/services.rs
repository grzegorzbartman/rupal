//! Services of `core.services.yml` for runtime storage.
//!
//! `state`, `lock` and `keyvalue.expirable` are declared here but have no
//! provider yet: they need the `database` connection service, which does not
//! exist yet. The services that depend on them (`private_key`, `csrf_token`,
//! `tempstore.private`, `tempstore.shared`) have providers, so they work as
//! soon as a module (or the kernel) defines the three roots.

use crate::lock::LockBackend;
use crate::private_key::{CsrfTokenGenerator, PrivateKey};
use crate::state::State;
use crate::tempstore::{KeyValueExpirableFactory, TempStoreFactory};
use rupal_kernel::{SettingsService, TimeService};
use rupal_service::{Inject, declare_service, service};

declare_service! {
    /// `state`
    pub struct StateService: "state" => State;
}

declare_service! {
    /// `lock`
    pub struct LockService: "lock" => dyn LockBackend;
}

declare_service! {
    /// `keyvalue.expirable`
    pub struct KeyValueExpirableService: "keyvalue.expirable" => dyn KeyValueExpirableFactory;
}

declare_service! {
    /// `private_key`
    pub struct PrivateKeyService: "private_key" => PrivateKey;
}

declare_service! {
    /// `csrf_token`
    pub struct CsrfTokenService: "csrf_token" => CsrfTokenGenerator;
}

declare_service! {
    /// `tempstore.private` (`PrivateTempStoreFactory`)
    pub struct PrivateTempStoreService: "tempstore.private" => TempStoreFactory;
}

declare_service! {
    /// `tempstore.shared` (`SharedTempStoreFactory`)
    pub struct SharedTempStoreService: "tempstore.shared" => TempStoreFactory;
}

/// `private_key`.
#[service(PrivateKeyService, module = "core")]
fn private_key(state: Inject<StateService>) -> PrivateKey {
    PrivateKey::new(state.0)
}

/// `csrf_token`.
#[service(CsrfTokenService, module = "core")]
fn csrf_token(
    private_key: Inject<PrivateKeyService>,
    settings: Inject<SettingsService>,
) -> CsrfTokenGenerator {
    CsrfTokenGenerator::new(private_key.0, settings.hash_salt.clone())
}

fn tempstore_factory(
    storage: Inject<KeyValueExpirableService>,
    lock: Inject<LockService>,
    time: Inject<TimeService>,
    settings: Inject<SettingsService>,
) -> TempStoreFactory {
    TempStoreFactory::new(storage.0, lock.0, time.0, settings.tempstore_expire)
}

/// `tempstore.private`.
#[service(PrivateTempStoreService, module = "core")]
fn tempstore_private(
    storage: Inject<KeyValueExpirableService>,
    lock: Inject<LockService>,
    time: Inject<TimeService>,
    settings: Inject<SettingsService>,
) -> TempStoreFactory {
    tempstore_factory(storage, lock, time, settings)
}

/// `tempstore.shared`.
#[service(SharedTempStoreService, module = "core")]
fn tempstore_shared(
    storage: Inject<KeyValueExpirableService>,
    lock: Inject<LockService>,
    time: Inject<TimeService>,
    settings: Inject<SettingsService>,
) -> TempStoreFactory {
    tempstore_factory(storage, lock, time, settings)
}
