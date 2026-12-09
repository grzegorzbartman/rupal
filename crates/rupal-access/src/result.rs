//! `Drupal\Core\Access\AccessResult` with its cacheability metadata.

use rupal_cache::{CacheableDependency, CacheableMetadata, MaxAge};

use crate::permissions::PermissionAccount;

/// The value of an access result without metadata: allowed, neutral or
/// forbidden. Combines like PHP (`andIf()`, `orIf()`) without cacheability.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AccessKind {
    /// `AccessResultAllowed`.
    Allowed,
    /// `AccessResultNeutral`.
    Neutral,
    /// `AccessResultForbidden`.
    Forbidden,
}

impl AccessKind {
    /// `andIf()`: forbidden wins, allowed only if both are allowed.
    #[must_use]
    pub fn and_if(self, other: Self) -> Self {
        match (self, other) {
            (Self::Forbidden, _) | (_, Self::Forbidden) => Self::Forbidden,
            (Self::Allowed, Self::Allowed) => Self::Allowed,
            _ => Self::Neutral,
        }
    }

    /// `orIf()`: forbidden wins, then allowed.
    #[must_use]
    pub fn or_if(self, other: Self) -> Self {
        match (self, other) {
            (Self::Forbidden, _) | (_, Self::Forbidden) => Self::Forbidden,
            (Self::Allowed, _) | (_, Self::Allowed) => Self::Allowed,
            _ => Self::Neutral,
        }
    }

    /// `AccessResult::allowedIf()` without a reason.
    #[must_use]
    pub fn allowed_if(condition: bool) -> Self {
        if condition {
            Self::Allowed
        } else {
            Self::Neutral
        }
    }

    /// The PHP class name without namespace (`AccessResultAllowed`, ...).
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Allowed => "allowed",
            Self::Neutral => "neutral",
            Self::Forbidden => "forbidden",
        }
    }
}

/// The conjunction of [`AccessResult::allowed_if_has_permissions`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Conjunction {
    /// `'AND'`: every permission.
    And,
    /// `'OR'`: one permission.
    Or,
}

/// `AccessResult`: a kind, a reason (neutral and forbidden only) and
/// cacheability metadata, with the merge rules of `orIf()`, `andIf()` and
/// `inheritCacheability()`.
#[derive(Debug, Clone, PartialEq, Eq)]
#[must_use]
pub struct AccessResult {
    kind: AccessKind,
    /// `$reason` of `AccessResultNeutral`/`AccessResultForbidden` (`NULL`
    /// and `''` read the same: `getReason()` casts to string).
    reason: String,
    cacheability: CacheableMetadata,
}

impl AccessResult {
    fn new(kind: AccessKind, reason: Option<&str>) -> Self {
        Self {
            kind,
            reason: reason.unwrap_or_default().to_owned(),
            cacheability: CacheableMetadata::new(),
        }
    }

    /// `AccessResult::allowed()`.
    pub fn allowed() -> Self {
        Self::new(AccessKind::Allowed, None)
    }

    /// `AccessResult::neutral($reason)`.
    pub fn neutral(reason: Option<&str>) -> Self {
        Self::new(AccessKind::Neutral, reason)
    }

    /// `AccessResult::forbidden($reason)`.
    pub fn forbidden(reason: Option<&str>) -> Self {
        Self::new(AccessKind::Forbidden, reason)
    }

    /// `AccessResult::allowedIf($condition, $reason)`.
    pub fn allowed_if(condition: bool, reason: Option<&str>) -> Self {
        if condition {
            Self::allowed()
        } else {
            Self::neutral(reason)
        }
    }

    /// `AccessResult::forbiddenIf($condition, $reason, $neutralReason)`.
    pub fn forbidden_if(
        condition: bool,
        reason: Option<&str>,
        neutral_reason: Option<&str>,
    ) -> Self {
        if condition {
            Self::forbidden(reason)
        } else {
            Self::neutral(neutral_reason)
        }
    }

    /// `AccessResult::allowedIfHasPermission($account, $permission)`.
    pub fn allowed_if_has_permission(account: &dyn PermissionAccount, permission: &str) -> Self {
        let mut result = Self::allowed_if(account.has_permission(permission), None)
            .with_contexts(&["user.permissions"]);
        result.set_reason(&format!("The '{permission}' permission is required."));
        result
    }

    /// `AccessResult::allowedIfHasPermissions($account, $permissions, $conjunction)`.
    pub fn allowed_if_has_permissions(
        account: &dyn PermissionAccount,
        permissions: &[&str],
        conjunction: Conjunction,
    ) -> Self {
        let access = if conjunction == Conjunction::And && !permissions.is_empty() {
            permissions.iter().all(|p| account.has_permission(p))
        } else {
            permissions.iter().any(|p| account.has_permission(p))
        };
        let mut result = Self::allowed_if(access, None);
        if !permissions.is_empty() {
            result.add_cache_contexts(&["user.permissions"]);
        }
        match permissions {
            [] => {}
            [one] => result.set_reason(&format!("The '{one}' permission is required.")),
            many => {
                let glue = match conjunction {
                    Conjunction::And => " AND ",
                    Conjunction::Or => " OR ",
                };
                let list: Vec<String> = many.iter().map(|p| format!("'{p}'")).collect();
                result.set_reason(&format!(
                    "The following permissions are required: {}.",
                    list.join(glue)
                ));
            }
        }
        result
    }

    /// The kind (allowed, neutral, forbidden).
    #[must_use]
    pub fn kind(&self) -> AccessKind {
        self.kind
    }

    /// `isAllowed()`.
    #[must_use]
    pub fn is_allowed(&self) -> bool {
        self.kind == AccessKind::Allowed
    }

    /// `isForbidden()`.
    #[must_use]
    pub fn is_forbidden(&self) -> bool {
        self.kind == AccessKind::Forbidden
    }

    /// `isNeutral()`.
    #[must_use]
    pub fn is_neutral(&self) -> bool {
        self.kind == AccessKind::Neutral
    }

    /// `getReason()`: `None` for an allowed result (it has no reason in
    /// PHP), else the reason (`""` when none was set).
    #[must_use]
    pub fn reason(&self) -> Option<&str> {
        (self.kind != AccessKind::Allowed).then_some(self.reason.as_str())
    }

    /// `setReason($reason)` where PHP checks `instanceof
    /// AccessResultReasonInterface`: no effect on an allowed result.
    pub fn set_reason(&mut self, reason: &str) {
        if self.kind != AccessKind::Allowed {
            reason.clone_into(&mut self.reason);
        }
    }

    /// [`Self::set_reason`] by value.
    pub fn with_reason(mut self, reason: &str) -> Self {
        self.set_reason(reason);
        self
    }

    /// The cacheability metadata.
    pub fn cacheability(&self) -> &CacheableMetadata {
        &self.cacheability
    }

    /// `addCacheContexts()`.
    pub fn add_cache_contexts(&mut self, contexts: &[&str]) -> &mut Self {
        let contexts: Vec<String> = contexts.iter().map(|c| (*c).to_owned()).collect();
        self.cacheability.add_contexts(&contexts);
        self
    }

    /// [`Self::add_cache_contexts`] by value.
    pub fn with_contexts(mut self, contexts: &[&str]) -> Self {
        self.add_cache_contexts(contexts);
        self
    }

    /// `addCacheTags()`.
    pub fn add_cache_tags(&mut self, tags: &[String]) -> &mut Self {
        self.cacheability.add_tags(tags);
        self
    }

    /// `setCacheMaxAge()`.
    pub fn set_cache_max_age(&mut self, max_age: MaxAge) -> &mut Self {
        self.cacheability.max_age = max_age;
        self
    }

    /// [`Self::set_cache_max_age`] by value.
    pub fn with_max_age(mut self, max_age: MaxAge) -> Self {
        self.set_cache_max_age(max_age);
        self
    }

    /// `addCacheableDependency()`.
    pub fn add_cacheable_dependency(&mut self, dep: &impl CacheableDependency) -> &mut Self {
        self.cacheability.add_dependency(dep);
        self
    }

    /// [`Self::add_cacheable_dependency`] by value.
    pub fn with_dependency(mut self, dep: &impl CacheableDependency) -> Self {
        self.add_cacheable_dependency(dep);
        self
    }

    /// `cachePerPermissions()`.
    pub fn cache_per_permissions(self) -> Self {
        self.with_contexts(&["user.permissions"])
    }

    /// `cachePerUser()`.
    pub fn cache_per_user(self) -> Self {
        self.with_contexts(&["user"])
    }

    fn max_age(&self) -> MaxAge {
        self.cacheability.max_age
    }

    /// `inheritCacheability($other)`: adds the other result's metadata;
    /// the max-age is the merged one when both are cacheable, else the
    /// other's (also when only this one is uncacheable: a PHP quirk).
    pub fn inherit_cacheability(&mut self, other: &Self) -> &mut Self {
        self.cacheability.add_dependency(&other.cacheability);
        if self.max_age() != MaxAge::UNCACHEABLE && other.max_age() != MaxAge::UNCACHEABLE {
            let merged = self.max_age().merge(other.max_age());
            self.cacheability.max_age = merged;
        } else {
            self.cacheability.max_age = other.max_age();
        }
        self
    }

    /// `orIf($other)`.
    pub fn or_if(&self, other: &Self) -> Self {
        let zero = self.max_age() == MaxAge::UNCACHEABLE;
        let other_cacheable = other.max_age() != MaxAge::UNCACHEABLE;
        let merge_other;
        let mut result;
        if self.is_forbidden() || other.is_forbidden() {
            result = Self::forbidden(None);
            merge_other = !self.is_forbidden() || (zero && other.is_forbidden());
            if self.is_forbidden() && !self.reason.is_empty() {
                result.reason.clone_from(&self.reason);
            } else if other.is_forbidden() && !other.reason.is_empty() {
                result.reason.clone_from(&other.reason);
            }
        } else if self.is_allowed() || other.is_allowed() {
            result = Self::allowed();
            merge_other =
                !self.is_allowed() || (zero && other.is_allowed()) || (!zero && other_cacheable);
        } else {
            result = Self::neutral(None);
            merge_other = zero || other_cacheable;
            if !self.reason.is_empty() {
                result.reason.clone_from(&self.reason);
            } else if !other.reason.is_empty() {
                result.reason.clone_from(&other.reason);
            }
        }
        result.inherit_cacheability(self);
        if merge_other {
            result.inherit_cacheability(other);
        }
        result
    }

    /// `andIf($other)`.
    pub fn and_if(&self, other: &Self) -> Self {
        let mut merge_other = false;
        let mut result;
        if self.is_forbidden() || other.is_forbidden() {
            result = Self::forbidden(None);
            if self.is_forbidden() {
                result.reason.clone_from(&self.reason);
            } else {
                result.reason.clone_from(&other.reason);
                merge_other = true;
            }
        } else if self.is_allowed() && other.is_allowed() {
            result = Self::allowed();
            merge_other = true;
        } else {
            result = Self::neutral(None);
            if self.is_neutral() {
                result.reason.clone_from(&self.reason);
            } else {
                merge_other = true;
                // `$other` is neutral here (allowed AND neutral).
                result.reason.clone_from(&other.reason);
            }
        }
        result.inherit_cacheability(self);
        if merge_other {
            result.inherit_cacheability(other);
            if self.max_age() == MaxAge::UNCACHEABLE && !result.is_forbidden() {
                result.cacheability.max_age = MaxAge::UNCACHEABLE;
            }
        }
        result
    }
}

impl CacheableDependency for AccessResult {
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

    fn ctx(r: &AccessResult) -> Vec<&str> {
        r.cacheability()
            .contexts
            .iter()
            .map(String::as_str)
            .collect()
    }

    #[test]
    fn or_if_and_if_merge_rules() {
        let a = AccessResult::allowed().with_contexts(&["a"]);
        let n = AccessResult::neutral(Some("n")).with_contexts(&["n"]);
        let f = AccessResult::forbidden(Some("f")).with_contexts(&["f"]);
        // Allowed OR neutral: both cacheable, so other's metadata merges.
        let r = a.or_if(&n);
        assert!(r.is_allowed());
        assert_eq!(ctx(&r), ["a", "n"]);
        // Forbidden OR anything: only this one's metadata.
        let r = f.or_if(&a);
        assert!(r.is_forbidden());
        assert_eq!(r.reason(), Some("f"));
        assert_eq!(ctx(&r), ["f"]);
        // Neutral OR neutral: reason of the first non-empty.
        let r = AccessResult::neutral(None).or_if(&n);
        assert_eq!(r.reason(), Some("n"));
        // Allowed AND neutral: neutral with other's reason and metadata.
        let r = a.and_if(&n);
        assert!(r.is_neutral());
        assert_eq!(r.reason(), Some("n"));
        assert_eq!(ctx(&r), ["a", "n"]);
        // Neutral AND allowed: this one only.
        let r = n.and_if(&a);
        assert_eq!(ctx(&r), ["n"]);
        // Uncacheable allowed AND allowed stays uncacheable.
        let z = AccessResult::allowed().with_max_age(MaxAge::UNCACHEABLE);
        let r = z.and_if(&AccessResult::allowed().with_max_age(MaxAge::Seconds(60)));
        assert_eq!(r.cacheability().max_age, MaxAge::UNCACHEABLE);
        // inheritCacheability quirk: uncacheable this, other 60 => 60.
        let mut r = AccessResult::neutral(None).with_max_age(MaxAge::UNCACHEABLE);
        r.inherit_cacheability(&AccessResult::allowed().with_max_age(MaxAge::Seconds(60)));
        assert_eq!(r.cacheability().max_age, MaxAge::Seconds(60));
    }
}
