//! The validation of `ConfigActionManager::applyAction()` and
//! `RecipeConfigInstaller::installRecipeConfig()`: config whose schema root
//! has the `FullyValidatable` constraint is validated, and a violation stops
//! the recipe with `InvalidConfigException`'s message.
//!
//! The validator is rupal-config's ([`rupal_config::schema::validate`]) with
//! [`SiteServices`]: constraints it cannot check (plugin managers, `Choice`
//! callbacks other than the langcodes) are skipped, never reported.

use rupal_config::DatabaseStorage;
use rupal_config::schema::{SchemaRegistry, SiteServices, TypedConfig};

use crate::entity::{Installed, Site};
use crate::{RecipeError, Result};

/// Validates `name` when its schema is fully validatable.
///
/// # Errors
///
/// [`RecipeError::InvalidConfig`] with PHP's message ("There were
/// validation errors in NAME:" and a "- path: message" line per violation);
/// a database error.
pub async fn fully_validate(
    site: &Site<'_>,
    inst: &Installed,
    registry: &SchemaRegistry,
    name: &str,
) -> Result<()> {
    let storage = DatabaseStorage::without_caches(site.conn);
    let Some(data) = storage.read("", name).await? else {
        return Ok(());
    };
    if !registry.has_config_schema(name).unwrap_or(false) {
        return Ok(());
    }
    let Ok(tree) = TypedConfig::create_from_name_and_data(registry, name, &data) else {
        return Ok(());
    };
    if !tree.is_fully_validatable(registry).unwrap_or(false) {
        return Ok(());
    }
    let services = SiteServices {
        config_names: storage.list_all("", "").await?,
        modules: inst.modules.clone(),
        themes: inst.themes.clone(),
        profile: (!inst.profile.is_empty()).then(|| inst.profile.clone()),
        site_root: None,
        config_objects: Default::default(),
    };
    let report = rupal_config::schema::validate(registry, &tree, &services)
        .map_err(|e| RecipeError::Data(format!("validation of {name}: {}", e.0)))?;
    if report.violations.is_empty() {
        return Ok(());
    }
    let mut lines = vec![format!("There were validation errors in {name}:")];
    for v in &report.violations {
        lines.push(format!("- {}: {}", v.property_path, v.message));
    }
    Err(RecipeError::InvalidConfig(lines.join("\n")))
}
