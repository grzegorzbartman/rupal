//! Rupal access API (`Drupal\Core\Access\AccessResult`,
//! `Drupal\Core\Session\AccessPolicyProcessor`),
//! guide `docs/guides/access.md`.
//!
//! - [`AccessResult`]: allowed / neutral / forbidden with a reason and
//!   cacheability metadata, `orIf()`/`andIf()` with PHP's merge rules;
//!   [`AccessKind`] is the value without metadata.
//! - [`AccessPolicyProcessor`]: `SuperUserAccessPolicy` (uid 1, parameter
//!   `security.enable_super_user`) and `UserRolesAccessPolicy` (`user.role.*`
//!   config, `is_admin` roles); [`Account`] is an account with its
//!   [`CalculatedPermissions`] and answers `hasPermission()`.
//!
//! Entity access control handlers are in `rupal-entity` (`access`).

mod permissions;
mod result;

pub use permissions::{
    AccessError, AccessPolicyProcessor, Account, CalculatedPermissions, PermissionAccount,
    Permissions, PermissionsMemo, Role, load_roles,
};
pub use result::{AccessKind, AccessResult, Conjunction};
