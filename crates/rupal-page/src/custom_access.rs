//! `_custom_access` callables of module crates (`CustomAccessCheck`):
//! rupal-http computes a route's `_custom_access` requirement with the
//! [`CustomAccessCheck`] of its callable, registered with
//! `inventory::submit!` (the media library
//! UI and its view displays).

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use rupal_php_compat::PhpArray;

/// The result of a custom access check (`AccessResult` without its
/// cacheability).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CustomAccess {
    /// `AccessResult::allowed()`.
    Allowed,
    /// `AccessResult::neutral()`.
    Neutral,
    /// `AccessResult::forbidden()`.
    Forbidden,
}

impl CustomAccess {
    /// `andIf()`.
    #[must_use]
    pub fn and_if(self, other: Self) -> Self {
        match (self, other) {
            (Self::Forbidden, _) | (_, Self::Forbidden) => Self::Forbidden,
            (Self::Allowed, Self::Allowed) => Self::Allowed,
            _ => Self::Neutral,
        }
    }

    /// `AccessResult::allowedIf()`.
    #[must_use]
    pub fn allowed_if(condition: bool) -> Self {
        if condition {
            Self::Allowed
        } else {
            Self::Neutral
        }
    }
}

/// A boxed future of a check.
pub type AccessFuture<'a> = Pin<Box<dyn Future<Output = Result<CustomAccess, String>> + Send + 'a>>;

/// Entity access of the router (the `_entity_access` and
/// `_entity_create_access` checks of rupal-http): entity type, operation
/// (`update`, or `create` with a bundle as the ID), entity ID or bundle.
/// `None`: not computed by Rupal.
pub type EntityAccessFn<'a> = &'a (
        dyn Fn(
    String,
    String,
    String,
) -> Pin<Box<dyn Future<Output = Result<Option<CustomAccess>, String>> + Send + 'a>>
            + Send
            + Sync
    );

/// What a check gets.
pub struct CustomAccessArgs<'a> {
    /// The site database.
    pub conn: &'a Arc<rupal_database::Connection>,
    /// `$settings['hash_salt']`.
    pub hash_salt: &'a str,
    /// The request query (`parse_str()`).
    pub query: &'a PhpArray,
    /// `$account->hasPermission()`.
    pub has_permission: &'a (dyn Fn(&str) -> bool + Send + Sync),
    /// Entity access of the router.
    pub entity_access: EntityAccessFn<'a>,
    /// The enabled modules.
    pub modules: &'a [String],
    /// The raw route parameters (`modules` => `node,user`).
    pub raw_parameters: &'a PhpArray,
}

impl std::fmt::Debug for CustomAccessArgs<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CustomAccessArgs")
            .field("query", &self.query)
            .finish_non_exhaustive()
    }
}

/// One `_custom_access` callable of a module crate.
pub struct CustomAccessCheck {
    /// The callable (`media_library.ui_builder:checkAccess`).
    pub callable: &'static str,
    /// The module that provides it (checked only when enabled).
    pub module: &'static str,
    /// The check.
    pub check: for<'a> fn(&'a CustomAccessArgs<'a>) -> AccessFuture<'a>,
}

impl std::fmt::Debug for CustomAccessCheck {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CustomAccessCheck")
            .field("callable", &self.callable)
            .finish_non_exhaustive()
    }
}

inventory::collect!(CustomAccessCheck);

/// The check of `callable` (leading backslashes ignored).
#[must_use]
pub fn find(callable: &str) -> Option<&'static CustomAccessCheck> {
    let c = callable.trim_start_matches('\\');
    inventory::iter::<CustomAccessCheck>
        .into_iter()
        .find(|k| k.callable.trim_start_matches('\\') == c)
}
