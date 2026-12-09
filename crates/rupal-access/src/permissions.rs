//! Permission calculation: `AccessPolicyProcessor` with the two core access
//! policies (`SuperUserAccessPolicy`, `UserRolesAccessPolicy`),
//! `CalculatedPermissions` and `PermissionChecker`.
//!
//! The processor runs the policies that apply to the `drupal` scope in
//! service order, merges their items (`RefinableCalculatedPermissions::
//! merge()`: an admin item wins, else the union of the permissions) and adds
//! the cache tag `access_policies`. The persistent and memory variation
//! caches of PHP are not ported: Rupal calculates the permissions once per
//! [`Account`] (the result is the same; only the lookups differ).

use std::collections::BTreeSet;

use rupal_cache::{CacheableDependency, CacheableMetadata, MaxAge};
use rupal_database::Connection;
use rupal_php_compat::Value;
use rupal_session::{AccountInterface, UserSession};

/// An account that can answer `hasPermission()`.
pub trait PermissionAccount: AccountInterface {
    /// `AccountInterface::hasPermission($permission)` (`PermissionChecker`).
    fn has_permission(&self, permission: &str) -> bool;
}

/// `CalculatedPermissionsItem` of the `drupal` scope: the admin flag and the
/// permission names (empty for an admin item, as in PHP).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Permissions {
    /// `isAdmin()`: every permission.
    pub is_admin: bool,
    /// `getPermissions()`.
    pub names: BTreeSet<String>,
}

impl Permissions {
    /// `CalculatedPermissionsItem::hasPermission()`.
    #[must_use]
    pub fn has(&self, permission: &str) -> bool {
        self.is_admin || self.names.contains(permission)
    }

    /// `RefinableCalculatedPermissions::mergeItems()`.
    fn merge(&mut self, other: &Self) {
        self.is_admin = self.is_admin || other.is_admin;
        if self.is_admin {
            self.names.clear();
        } else {
            self.names.extend(other.names.iter().cloned());
        }
    }
}

/// `CalculatedPermissions`: the `drupal` scope item (if any policy added
/// one) and the cacheability of the calculation.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CalculatedPermissions {
    /// `getItem()`.
    pub item: Option<Permissions>,
    /// Cache contexts (the policies' persistent contexts), tags (the role
    /// config tags, `access_policies`) and max-age.
    pub cacheability: CacheableMetadata,
}

impl CalculatedPermissions {
    /// `PermissionChecker::hasPermission()`: false without an item.
    #[must_use]
    pub fn has_permission(&self, permission: &str) -> bool {
        self.item.as_ref().is_some_and(|i| i.has(permission))
    }

    fn add_item(&mut self, item: Permissions) {
        match &mut self.item {
            Some(existing) => existing.merge(&item),
            None => {
                let mut item = item;
                if item.is_admin {
                    item.names.clear();
                }
                self.item = Some(item);
            }
        }
    }
}

/// A `user_role` config entity, as the roles policy reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Role {
    /// The role ID.
    pub id: String,
    /// `isAdmin()`.
    pub is_admin: bool,
    /// `getPermissions()`.
    pub permissions: Vec<String>,
}

impl Role {
    /// A role from its config data (`user.role.<id>`).
    #[must_use]
    pub fn from_config(id: &str, data: &Value) -> Self {
        let is_admin = matches!(data.get("is_admin"), Some(Value::Bool(true)))
            || matches!(data.get("is_admin"), Some(Value::Int(1)));
        let permissions = data
            .get("permissions")
            .and_then(Value::as_array)
            .map(|list| {
                list.iter()
                    .filter_map(|(_, p)| p.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default();
        Self {
            id: id.to_owned(),
            is_admin,
            permissions,
        }
    }

    /// The config entity's cache tags (`config:user.role.<id>`).
    #[must_use]
    pub fn cache_tags(&self) -> Vec<String> {
        vec![format!("config:user.role.{}", self.id)]
    }
}

/// Errors of the permission lookups.
#[derive(Debug)]
pub struct AccessError(pub String);

impl std::fmt::Display for AccessError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for AccessError {}

/// `EntityStorage::loadMultiple($rids)` for `user_role` from the active
/// config storage (no config overrides). Missing roles are skipped; the
/// order is the order of `rids`.
///
/// # Errors
///
/// A database error.
pub async fn load_roles(conn: &Connection, rids: &[String]) -> Result<Vec<Role>, AccessError> {
    // `config.storage` (CachedStorage): one cache query for all roles.
    let storage = rupal_config::DatabaseStorage::cached(conn);
    let names: Vec<String> = rids.iter().map(|rid| format!("user.role.{rid}")).collect();
    let found = storage
        .read_multiple("", &names)
        .await
        .map_err(|e| AccessError(e.to_string()))?;
    let mut roles = Vec::new();
    for (rid, name) in rids.iter().zip(&names) {
        if let Some((_, data)) = found.iter().find(|(n, _)| n == name) {
            roles.push(Role::from_config(rid, data));
        }
    }
    Ok(roles)
}

/// `AccessPolicyProcessor` with the core policies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AccessPolicyProcessor {
    /// The `security.enable_super_user` container parameter (default
    /// TRUE): when FALSE, `SuperUserAccessPolicyPass` removes the super user
    /// policy.
    pub enable_super_user: bool,
}

impl Default for AccessPolicyProcessor {
    fn default() -> Self {
        Self {
            enable_super_user: true,
        }
    }
}

impl AccessPolicyProcessor {
    /// `processAccessPolicies($account)` with the account's roles already
    /// loaded (`roles` = `loadMultiple($account->getRoles())`).
    #[must_use]
    pub fn process(&self, account: &dyn AccountInterface, roles: &[Role]) -> CalculatedPermissions {
        let mut calculated = CalculatedPermissions::default();
        // SuperUserAccessPolicy (registered first in core.services.yml).
        if self.enable_super_user {
            calculated
                .cacheability
                .add_contexts(&["user.is_super_user".to_owned()]);
            if account.id() == 1 {
                calculated.add_item(Permissions {
                    is_admin: true,
                    names: BTreeSet::new(),
                });
            }
        }
        // UserRolesAccessPolicy.
        let mut policy = CacheableMetadata::new();
        policy.add_contexts(&["user.roles".to_owned()]);
        for role in roles {
            calculated.add_item(Permissions {
                is_admin: role.is_admin,
                names: role.permissions.iter().cloned().collect(),
            });
            policy.add_tags(&role.cache_tags());
        }
        calculated.cacheability.add_dependency(&policy);
        calculated
            .cacheability
            .add_tags(&["access_policies".to_owned()]);
        calculated
    }

    /// Loads the account's roles and calculates its permissions.
    ///
    /// # Errors
    ///
    /// A database error.
    ///
    /// Inside [`PermissionsMemo::scope`] (`rupal-http` runs each request in
    /// one) the result is kept for the request, like PHP's memory cache
    /// `cache.access_policy_memory`: the access checks of one page read the
    /// account's roles once, not once per check. A config write in the
    /// request ([`rupal_config::write_generation`], a saved role) makes the
    /// next call calculate again.
    pub async fn calculate(
        &self,
        conn: &Connection,
        account: &dyn AccountInterface,
    ) -> Result<CalculatedPermissions, AccessError> {
        let key = MemoKey {
            uid: account.id(),
            roles: account.roles(false),
            enable_super_user: self.enable_super_user,
            config: rupal_config::write_generation(),
        };
        if let Some(c) = MEMO.try_with(|m| m.get(&key)).ok().flatten() {
            return Ok(c);
        }
        let roles = load_roles(conn, &key.roles).await?;
        let calculated = self.process(account, &roles);
        let _ = MEMO.try_with(|m| m.set(key, &calculated));
        Ok(calculated)
    }
}

/// What a calculation depends on: the account, its roles, the processor
/// and the role config.
#[derive(Debug, Clone, PartialEq, Eq)]
struct MemoKey {
    uid: u64,
    roles: Vec<String>,
    enable_super_user: bool,
    config: u64,
}

/// The calculated permissions of one request
/// ([`AccessPolicyProcessor::calculate`]).
#[derive(Debug, Default)]
pub struct PermissionsMemo {
    items: std::sync::Mutex<Vec<(MemoKey, CalculatedPermissions)>>,
}

tokio::task_local! {
    static MEMO: PermissionsMemo;
}

impl PermissionsMemo {
    /// Runs `fut` (a request) with a new, empty memo.
    pub async fn scope<F: std::future::Future>(fut: F) -> F::Output {
        MEMO.scope(PermissionsMemo::default(), fut).await
    }

    fn get(&self, key: &MemoKey) -> Option<CalculatedPermissions> {
        let items = self.items.lock().unwrap_or_else(|e| e.into_inner());
        items.iter().find(|(k, _)| k == key).map(|(_, c)| c.clone())
    }

    fn set(&self, key: MemoKey, calculated: &CalculatedPermissions) {
        let mut items = self.items.lock().unwrap_or_else(|e| e.into_inner());
        // A request checks one or two accounts; a bound all the same.
        if items.len() >= 8 {
            items.clear();
        }
        items.retain(|(k, _)| k != &key);
        items.push((key, calculated.clone()));
    }
}

/// An account with its calculated permissions: what PHP's `UserSession`
/// or `User` entity answers through the `permission_checker` service.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    /// The account (uid, name, roles).
    pub session: UserSession,
    /// Its permissions.
    pub permissions: CalculatedPermissions,
}

impl Account {
    /// The account with permissions from the given roles.
    #[must_use]
    pub fn new(session: UserSession, processor: AccessPolicyProcessor, roles: &[Role]) -> Self {
        let permissions = processor.process(&session, roles);
        Self {
            session,
            permissions,
        }
    }

    /// Loads the roles of `session` from config and calculates its
    /// permissions.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn load(
        conn: &Connection,
        session: UserSession,
        processor: AccessPolicyProcessor,
    ) -> Result<Self, AccessError> {
        let permissions = processor.calculate(conn, &session).await?;
        Ok(Self {
            session,
            permissions,
        })
    }
}

impl AccountInterface for Account {
    fn id(&self) -> u64 {
        self.session.id()
    }
    fn roles(&self, exclude_locked_roles: bool) -> Vec<String> {
        self.session.roles(exclude_locked_roles)
    }
    fn account_name(&self) -> String {
        self.session.account_name()
    }
}

impl PermissionAccount for Account {
    fn has_permission(&self, permission: &str) -> bool {
        self.permissions.has_permission(permission)
    }
}

impl CacheableDependency for CalculatedPermissions {
    fn cache_contexts(&self) -> &[String] {
        &self.cacheability.contexts
    }
    fn cache_tags(&self) -> &[String] {
        &self.cacheability.tags
    }
    fn cache_max_age(&self) -> MaxAge {
        self.cacheability.max_age
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(uid: u64, roles: &[&str]) -> UserSession {
        UserSession {
            uid,
            roles: roles.iter().map(|r| (*r).to_owned()).collect(),
            ..UserSession::anonymous()
        }
    }

    #[test]
    fn super_user_roles_and_admin_roles() {
        let editor = Role {
            id: "editor".into(),
            is_admin: false,
            permissions: vec!["access content".into(), "edit own article content".into()],
        };
        let auth = Role {
            id: "authenticated".into(),
            is_admin: false,
            permissions: vec!["access content".into()],
        };
        let admin = Role {
            id: "administrator".into(),
            is_admin: true,
            permissions: vec![],
        };
        let p = AccessPolicyProcessor::default();
        let a = Account::new(
            session(2, &["authenticated", "editor"]),
            p,
            &[auth.clone(), editor],
        );
        assert!(a.has_permission("edit own article content"));
        assert!(!a.has_permission("administer nodes"));
        assert_eq!(
            a.permissions.cacheability.contexts,
            ["user.is_super_user", "user.roles"]
        );
        assert_eq!(
            a.permissions.cacheability.tags,
            [
                "config:user.role.authenticated",
                "config:user.role.editor",
                "access_policies"
            ]
        );
        let one = Account::new(
            session(1, &["authenticated"]),
            p,
            std::slice::from_ref(&auth),
        );
        assert!(one.has_permission("anything"));
        let off = AccessPolicyProcessor {
            enable_super_user: false,
        };
        let one = Account::new(
            session(1, &["authenticated"]),
            off,
            std::slice::from_ref(&auth),
        );
        assert!(!one.has_permission("anything"));
        assert_eq!(one.permissions.cacheability.contexts, ["user.roles"]);
        let adm = Account::new(
            session(3, &["authenticated", "administrator"]),
            p,
            &[auth, admin],
        );
        assert!(adm.has_permission("anything"));
        assert!(
            adm.permissions
                .item
                .as_ref()
                .is_some_and(|i| i.names.is_empty())
        );
        // No roles loaded: no item, no permission.
        let none = Account::new(session(0, &["anonymous"]), p, &[]);
        assert!(none.permissions.item.is_none());
        assert!(!none.has_permission("access content"));
    }
}
