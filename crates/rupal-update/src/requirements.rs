//! `hook_requirements('update')` / `hook_update_requirements()`
//! (`DatabaseUpdate::getRequirements()`): the update checks of
//! `SystemRequirementsHooks::checkRequirements('update')` that concern the
//! update system, the minimum schema check, and the requirements other crates
//! register.

use indexmap::IndexMap;

use crate::bookkeeping::CORE_MINIMUM_SCHEMA_VERSION;
use crate::registry::Registry;

/// `RequirementSeverity`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    /// Info (-1 in PHP).
    Info,
    /// OK (0).
    Ok,
    /// Warning (1).
    Warning,
    /// Error (2).
    Error,
}

/// One requirement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Requirement {
    /// `title`.
    pub title: String,
    /// `value`.
    pub value: Option<String>,
    /// `description` (HTML).
    pub description: Option<String>,
    /// `severity` (`None`: not set, OK).
    pub severity: Option<Severity>,
}

/// What a requirements check reads.
#[derive(Debug)]
pub struct RequirementsInput<'a> {
    /// The update registry.
    pub registry: &'a Registry,
    /// Enabled modules (module list order).
    pub modules: &'a [String],
    /// Human names of modules (`info.yml` `name`); the machine name is used
    /// when missing.
    pub module_names: &'a IndexMap<String, String>,
    /// `system.schema`.
    pub installed: &'a IndexMap<String, i64>,
    /// `post_update.existing_updates`.
    pub existing_post_updates: &'a [String],
    /// `core.equivalent_updates`: module => (future update, ran update,
    /// future version string).
    pub equivalent_updates: &'a IndexMap<String, Vec<(i64, i64, String)>>,
}

/// A registered `hook_update_requirements()` implementation.
#[derive(Debug)]
pub struct UpdateRequirements {
    /// The module.
    pub module: &'static str,
    /// The check.
    pub check: fn(&RequirementsInput<'_>) -> Vec<(String, Requirement)>,
}

inventory::collect!(UpdateRequirements);

fn name<'a>(input: &'a RequirementsInput<'_>, module: &'a str) -> &'a str {
    input
        .module_names
        .get(module)
        .map_or(module, String::as_str)
}

fn installed(input: &RequirementsInput<'_>, module: &str) -> i64 {
    input
        .installed
        .get(module)
        .copied()
        .unwrap_or(crate::bookkeeping::SCHEMA_UNINSTALLED)
}

/// The `update` phase checks of `SystemRequirementsHooks` that belong to the
/// update system: `hook_update_last_removed()`, `hook_removed_post_updates()`
/// and equivalent updates of missing code.
#[must_use]
pub fn system_update_requirements(input: &RequirementsInput<'_>) -> Vec<(String, Requirement)> {
    let mut out = Vec::new();
    let mut too_old: IndexMap<&str, (i64, i64)> = IndexMap::new();
    for module in input.modules {
        if let Some(last) = input.registry.last_removed(module)
            && last > installed(input, module)
        {
            too_old.insert(module, (last, installed(input, module)));
        }
    }
    if too_old.contains_key("user") {
        out.push((
            "user_update_last_removed".to_owned(),
            Requirement {
                title: "The version of Drupal you are trying to update from is too old".into(),
                value: None,
                description: Some("Updating to Drupal 10 is only supported from Drupal version 9.4.0 or higher. If you are trying to update from an older version, first update to the latest version of Drupal 9. (<a href=\"https://www.drupal.org/docs/upgrading-drupal/drupal-8-and-higher\">Drupal upgrade guide</a>)".into()),
                severity: Some(Severity::Error),
            },
        ));
    } else {
        for (module, (last, inst)) in &too_old {
            let n = name(input, module);
            out.push((
                format!("{module}_update_last_removed"),
                Requirement {
                    title: format!("Unsupported schema version: {n}"),
                    value: None,
                    description: Some(format!("The installed version of the <em class=\"placeholder\">{n}</em> module is too old to update. Update to an intermediate version first (last removed version: {last}, installed version: {inst}).")),
                    severity: Some(Severity::Error),
                },
            ));
        }
    }
    let mut missing_any = false;
    if too_old.is_empty() {
        for module in input.modules {
            let removed = input.registry.removed_post_updates(module);
            let missing: Vec<&str> = removed
                .iter()
                .map(|(f, _)| *f)
                .filter(|f| !input.existing_post_updates.iter().any(|e| e == f))
                .collect();
            if missing.is_empty() {
                continue;
            }
            missing_any = true;
            let mut versions: Vec<&str> = Vec::new();
            for (f, v) in removed {
                if missing.contains(f) && !versions.contains(v) {
                    versions.push(v);
                }
            }
            let n = name(input, module);
            let description = if versions.len() == 1 {
                format!(
                    "The installed version of the <em class=\"placeholder\">{n}</em> module is too old to update. Update to a version prior to {} first (missing updates: {}).",
                    versions.join(", "),
                    missing.join(", ")
                )
            } else {
                format!(
                    "The installed version of the <em class=\"placeholder\">{n}</em> module is too old to update. Update first to a version prior to all of the following: {} (missing updates: {}).",
                    versions.join(", "),
                    missing.join(", ")
                )
            };
            out.push((
                format!("{module}_post_update_removed"),
                Requirement {
                    title: format!("Missing updates for: {n}"),
                    value: None,
                    description: Some(description),
                    severity: Some(Severity::Error),
                },
            ));
        }
    }
    if !missing_any {
        for (module, list) in input.equivalent_updates {
            for (future, ran, version) in list {
                let (future, ran) = (*future, *ran);
                if input.registry.update(module, ran).is_none()
                    && input.registry.update(module, future).is_none()
                {
                    let n = name(input, module);
                    out.push((
                        format!("{module}_equivalent_update_missing"),
                        Requirement {
                            title: format!("Missing updates for: {n}"),
                            value: None,
                            description: Some(format!("The version of the <em class=\"placeholder\">{n}</em> module that you are attempting to update to is missing update {future} (which was marked as an equivalent by {ran}). Update to at least Drupal Core {version}.")),
                            severity: Some(Severity::Error),
                        },
                    ));
                    break;
                }
            }
        }
    }
    out
}

/// `DatabaseUpdate::systemSchemaRequirements()`.
#[must_use]
pub fn system_schema_requirements(system_schema: i64) -> (String, Requirement) {
    let req = if system_schema >= CORE_MINIMUM_SCHEMA_VERSION {
        Requirement {
            title: "Minimum schema version".into(),
            value: Some("The installed schema version meets the minimum.".into()),
            description: Some(format!("Schema version: {system_schema}")),
            severity: None,
        }
    } else {
        Requirement {
            title: "Minimum schema version".into(),
            value: Some("The installed schema version does not meet the minimum.".into()),
            description: Some(format!(
                "Your system schema version is {system_schema}. Updating directly from a schema version prior to 8000 is not supported. You must upgrade your site to Drupal 8 (or later), see https://www.drupal.org/docs/upgrading-drupal."
            )),
            severity: Some(Severity::Error),
        }
    };
    ("minimum schema".to_owned(), req)
}

/// `DatabaseUpdate::getRequirements()` without `fixMissingSchema()` (the
/// runner does that first): the system checks, the registered
/// implementations of enabled modules, then the minimum schema check.
#[must_use]
pub fn get_requirements(input: &RequirementsInput<'_>) -> IndexMap<String, Requirement> {
    let mut out: IndexMap<String, Requirement> = IndexMap::new();
    for module in input.modules {
        if module == "system" {
            out.extend(system_update_requirements(input));
        }
        for r in inventory::iter::<UpdateRequirements>
            .into_iter()
            .filter(|r| r.module == module)
        {
            out.extend((r.check)(input));
        }
    }
    let (k, v) = system_schema_requirements(
        input
            .installed
            .get("system")
            .copied()
            .unwrap_or(crate::bookkeeping::SCHEMA_UNINSTALLED),
    );
    out.entry(k).or_insert(v);
    out
}

/// The highest severity (`drush_drupal_requirements_severity()`).
#[must_use]
pub fn max_severity(requirements: &IndexMap<String, Requirement>) -> Severity {
    requirements
        .values()
        .filter_map(|r| r.severity)
        .max()
        .unwrap_or(Severity::Ok)
}
