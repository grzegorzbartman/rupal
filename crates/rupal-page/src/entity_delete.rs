//! `EntityStorageInterface::delete()` of one content entity by the module
//! crate that owns the entity type: the
//! "Delete all" batch of `PrepareModulesEntityUninstallForm` in the system
//! module deletes through these registrations, so each entity type's
//! side effects (path aliases, grants, file usage, ...) are its module's.
//! An entity type without a registration is not deleted (501). A config
//! entity type registers a [`ConfigEntityDelete`] (string IDs).

use std::future::Future;
use std::pin::Pin;

use crate::PageContext;
use crate::controller::ControllerRequest;

/// The future of [`EntityDelete::delete`].
pub type DeleteFuture<'a> = Pin<Box<dyn Future<Output = Result<(), String>> + Send + 'a>>;

/// The delete of one entity type, registered with `inventory::submit!`.
pub struct EntityDelete {
    /// The entity type ID (`node`).
    pub entity_type: &'static str,
    /// Deletes the entity with this ID.
    pub delete: for<'a> fn(&'a PageContext, &'a ControllerRequest, i64) -> DeleteFuture<'a>,
}

impl std::fmt::Debug for EntityDelete {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EntityDelete")
            .field("entity_type", &self.entity_type)
            .finish_non_exhaustive()
    }
}

inventory::collect!(EntityDelete);

/// The registration of `entity_type`.
#[must_use]
pub fn find(entity_type: &str) -> Option<&'static EntityDelete> {
    inventory::iter::<EntityDelete>
        .into_iter()
        .find(|d| d.entity_type == entity_type)
}

/// The delete of one config entity of a type (string IDs), registered with
/// `inventory::submit!`: the "Delete all" batch deletes each config entity
/// of the type through it (`ConfigEntityStorage::delete()` with the type's
/// side effects). A config entity type without one answers 501.
pub struct ConfigEntityDelete {
    /// The config entity type ID (`user_role`).
    pub entity_type: &'static str,
    /// Deletes the config entity with this ID.
    pub delete: for<'a> fn(&'a PageContext, &'a ControllerRequest, &'a str) -> DeleteFuture<'a>,
}

impl std::fmt::Debug for ConfigEntityDelete {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConfigEntityDelete")
            .field("entity_type", &self.entity_type)
            .finish_non_exhaustive()
    }
}

inventory::collect!(ConfigEntityDelete);

/// The config entity registration of `entity_type`.
#[must_use]
pub fn find_config(entity_type: &str) -> Option<&'static ConfigEntityDelete> {
    inventory::iter::<ConfigEntityDelete>
        .into_iter()
        .find(|d| d.entity_type == entity_type)
}
