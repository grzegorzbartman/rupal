//! `AccountInterface`, `UserSession`, `AnonymousUserSession`, `AccountProxy`
//! (minimal: ID, name, roles, authenticated).

use rupal_keyvalue::CurrentUser;
use std::sync::{Arc, RwLock};

/// `AccountInterface::ANONYMOUS_ROLE`.
pub const ANONYMOUS_ROLE: &str = "anonymous";
/// `AccountInterface::AUTHENTICATED_ROLE`.
pub const AUTHENTICATED_ROLE: &str = "authenticated";

/// `Drupal\Core\Session\AccountInterface`.
pub trait AccountInterface: Send + Sync + std::fmt::Debug {
    /// `id()`: 0 for anonymous.
    fn id(&self) -> u64;
    /// `getRoles($exclude_locked_roles)`.
    fn roles(&self, exclude_locked_roles: bool) -> Vec<String>;
    /// `getAccountName()`.
    fn account_name(&self) -> String;
    /// `isAuthenticated()`.
    fn is_authenticated(&self) -> bool {
        self.id() > 0
    }
    /// `isAnonymous()`.
    fn is_anonymous(&self) -> bool {
        self.id() == 0
    }
    /// `hasRole($rid)`.
    fn has_role(&self, rid: &str) -> bool {
        self.roles(false).iter().any(|r| r == rid)
    }
}

/// `Drupal\Core\Session\UserSession`: an account loaded for a request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserSession {
    /// `uid`.
    pub uid: u64,
    /// `name`.
    pub name: String,
    /// Role IDs, `authenticated` (or `anonymous`) first.
    pub roles: Vec<String>,
    /// `mail`.
    pub mail: String,
    /// `timezone`.
    pub timezone: String,
    /// `preferred_langcode`.
    pub preferred_langcode: String,
    /// `preferred_admin_langcode`.
    pub preferred_admin_langcode: String,
}

impl UserSession {
    /// `AnonymousUserSession`.
    pub fn anonymous() -> Self {
        Self {
            uid: 0,
            name: String::new(),
            roles: vec![ANONYMOUS_ROLE.to_owned()],
            mail: String::new(),
            timezone: String::new(),
            preferred_langcode: String::new(),
            preferred_admin_langcode: String::new(),
        }
    }
}

impl AccountInterface for UserSession {
    fn id(&self) -> u64 {
        self.uid
    }

    fn roles(&self, exclude_locked_roles: bool) -> Vec<String> {
        self.roles
            .iter()
            .filter(|r| {
                !exclude_locked_roles
                    || (r.as_str() != ANONYMOUS_ROLE && r.as_str() != AUTHENTICATED_ROLE)
            })
            .cloned()
            .collect()
    }

    fn account_name(&self) -> String {
        self.name.clone()
    }
}

/// `Drupal\Core\Session\AccountProxy` (`current_user`): anonymous until an
/// authentication provider sets the account.
#[derive(Debug)]
pub struct AccountProxy {
    account: RwLock<Arc<dyn AccountInterface>>,
}

impl Default for AccountProxy {
    fn default() -> Self {
        Self {
            account: RwLock::new(Arc::new(UserSession::anonymous())),
        }
    }
}

impl AccountProxy {
    /// `setAccount($account)`.
    pub fn set_account(&self, account: Arc<dyn AccountInterface>) {
        *self.account.write().unwrap_or_else(|e| e.into_inner()) = account;
    }

    /// `getAccount()`.
    pub fn account(&self) -> Arc<dyn AccountInterface> {
        self.account
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// The current user for TempStore (`rupal_keyvalue::CurrentUser`).
    pub fn current_user(&self) -> CurrentUser {
        CurrentUser { uid: self.id() }
    }
}

impl AccountInterface for AccountProxy {
    fn id(&self) -> u64 {
        self.account().id()
    }

    fn roles(&self, exclude_locked_roles: bool) -> Vec<String> {
        self.account().roles(exclude_locked_roles)
    }

    fn account_name(&self) -> String {
        self.account().account_name()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proxy_and_roles() {
        let p = AccountProxy::default();
        assert!(p.is_anonymous());
        assert_eq!(p.roles(false), vec!["anonymous"]);
        assert!(p.roles(true).is_empty());
        p.set_account(Arc::new(UserSession {
            uid: 1,
            name: "admin".into(),
            roles: vec!["authenticated".into(), "administrator".into()],
            ..UserSession::anonymous()
        }));
        assert!(p.is_authenticated());
        assert_eq!(p.roles(true), vec!["administrator"]);
        assert!(p.has_role("authenticated"));
        assert_eq!(p.current_user(), CurrentUser { uid: 1 });
    }
}
