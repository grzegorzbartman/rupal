//! `hook_runtime_requirements()` as a typed registration and
//! `SystemManager::listRequirements()` (the status report, `system.status`).
//!
//! A module crate registers its runtime checks with [`RuntimeRequirements`]:
//!
//! ```ignore
//! inventory::submit! {
//!     rupal_page::requirements::RuntimeRequirements {
//!         module: "my_module",
//!         check: my_requirements,
//!     }
//! }
//! ```
//!
//! The severities are those of the update phase
//! (`rupal_update::requirements::Severity`, `RequirementSeverity`): one type
//! for both phases.

use std::sync::Arc;

use indexmap::IndexMap;
use rupal_php_compat::{PhpArray, Value};

pub use rupal_update::requirements::Severity;

use crate::controller::ControllerRequest;
use crate::{PageContext, PageError};

/// One runtime requirement (an entry of `hook_runtime_requirements()`).
#[derive(Debug, Clone, PartialEq)]
pub struct RuntimeRequirement {
    /// `title` (translated).
    pub title: String,
    /// `value`: a render array (`#markup` for text, see [`markup`]).
    pub value: Option<Value>,
    /// `description`: a render array.
    pub description: Option<Value>,
    /// `severity`; `None` is `RequirementSeverity::Info` on the report.
    pub severity: Option<Severity>,
    /// `weight` (the report sorts by it, then by title).
    pub weight: Option<i64>,
}

impl RuntimeRequirement {
    /// A requirement with a title, a text value (HTML) and a severity.
    #[must_use]
    pub fn new(title: impl Into<String>, value: impl Into<String>, severity: Severity) -> Self {
        Self {
            title: title.into(),
            value: Some(markup(value)),
            description: None,
            severity: Some(severity),
            weight: None,
        }
    }

    /// Sets the description (HTML).
    #[must_use]
    pub fn describe(mut self, description: impl Into<String>) -> Self {
        self.description = Some(markup(description));
        self
    }

    /// Sets the weight.
    #[must_use]
    pub fn weight(mut self, weight: i64) -> Self {
        self.weight = Some(weight);
        self
    }

    /// The severity of the report: `Info` when none is set.
    #[must_use]
    pub fn severity_or_info(&self) -> Severity {
        self.severity.unwrap_or(Severity::Info)
    }
}

/// `['#markup' => $html]`.
#[must_use]
pub fn markup(html: impl Into<String>) -> Value {
    let mut a = PhpArray::new();
    a.insert("#markup", Value::str(&html.into()));
    Value::Array(a)
}

/// The future of a runtime requirements check.
pub type RequirementsFuture<'a> =
    futures::future::BoxFuture<'a, Result<Vec<(String, RuntimeRequirement)>, PageError>>;

/// A registered `hook_runtime_requirements()` implementation.
#[derive(Debug)]
pub struct RuntimeRequirements {
    /// The module (the check runs when it is enabled).
    pub module: &'static str,
    /// The check: (key, requirement) pairs.
    pub check: for<'a> fn(&'a PageContext, &'a Arc<ControllerRequest>) -> RequirementsFuture<'a>,
}

inventory::collect!(RuntimeRequirements);

/// `RequirementSeverity::status()`: `checked`, `ok`, `warning`, `error`.
#[must_use]
pub fn status(severity: Severity) -> &'static str {
    match severity {
        Severity::Info => "checked",
        Severity::Ok => "ok",
        Severity::Warning => "warning",
        Severity::Error => "error",
    }
}

/// `SystemManager::listRequirements()`: the checks of the enabled modules
/// (module list order), sorted by weight; requirements without a weight by
/// title (`strcasecmp`). A later module's key replaces an earlier one
/// (`array_merge()`).
///
/// # Errors
///
/// An error of a check.
pub async fn list_requirements(
    ctx: &PageContext,
    request: &Arc<ControllerRequest>,
) -> Result<IndexMap<String, RuntimeRequirement>, PageError> {
    let mut checks: Vec<&RuntimeRequirements> = inventory::iter::<RuntimeRequirements>
        .into_iter()
        .filter(|r| ctx.module_exists(r.module))
        .collect();
    let position = |m: &str| {
        ctx.modules
            .iter()
            .position(|x| x == m)
            .unwrap_or(usize::MAX)
    };
    checks.sort_by_key(|r| position(r.module));
    let mut out: IndexMap<String, RuntimeRequirement> = IndexMap::new();
    for check in checks {
        for (key, requirement) in (check.check)(ctx, request).await? {
            out.insert(key, requirement);
        }
    }
    sort_requirements(&mut out);
    Ok(out)
}

/// The `uasort()` of `listRequirements()` as a total order: the weight (0
/// when missing), then the lower-case title of requirements without a
/// weight; equal keys keep their order (PHP's sort is stable).
pub fn sort_requirements(requirements: &mut IndexMap<String, RuntimeRequirement>) {
    requirements.sort_by_cached_key(|_, r| {
        (
            r.weight.unwrap_or(0),
            r.weight.is_none(),
            if r.weight.is_none() {
                r.title.to_lowercase()
            } else {
                String::new()
            },
        )
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sorts_by_weight_then_title() {
        let mut m = IndexMap::new();
        m.insert(
            "b".to_owned(),
            RuntimeRequirement::new("Web server", "x", Severity::Info),
        );
        m.insert(
            "a".to_owned(),
            RuntimeRequirement::new("database system", "x", Severity::Info),
        );
        m.insert(
            "drupal".to_owned(),
            RuntimeRequirement::new("Rupal", "x", Severity::Info).weight(-10),
        );
        sort_requirements(&mut m);
        assert_eq!(m.keys().collect::<Vec<_>>(), ["drupal", "a", "b"]);
    }
}
