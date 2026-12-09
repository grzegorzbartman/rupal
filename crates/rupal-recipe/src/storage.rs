//! The config storages of a recipe: `ConfigConfigurator::getConfigStorage()`
//! (the recipe's `config/` folder, then the imported extensions' default
//! config, `install` + `optional`, from their crates, `AllowListConfigStorage`,
//! `RecipeConfigStorageWrapper`), read into an ordered map.

use indexmap::IndexMap;
use rupal_config::default_config::Collection;
use rupal_installer::config::{default_config, read_config_dir};
use rupal_php_compat::{PhpArray, Value};

use crate::recipe::{ConfigConfigurator, SiteInfo, Strict};
use crate::{RecipeError, Result};

/// A read config storage: name → data, in `listAll()` order. The first
/// storage of a chain wins for a name.
pub type RecipeStorage = IndexMap<String, PhpArray>;

fn add(out: &mut RecipeStorage, items: Vec<(String, PhpArray)>, allow: Option<&[String]>) {
    for (name, data) in items {
        if allow.is_some_and(|a| !a.contains(&name)) {
            continue;
        }
        out.entry(name).or_insert(data);
    }
}

/// `getConfigStorage()`; `active` are the names of the active storage.
///
/// # Errors
///
/// `<ext> is not a theme or module` (PHP's `RuntimeException`), a file that
/// does not parse.
pub fn config_storage(
    c: &ConfigConfigurator,
    site: &SiteInfo,
    active: &[String],
) -> Result<RecipeStorage> {
    let mut out = RecipeStorage::new();
    if let Some(dir) = &c.recipe_config_directory {
        add(&mut out, read_config_dir(dir)?, None);
    }
    if let Some(Value::Array(import)) = c.config.get("import") {
        for (k, names) in import.iter() {
            if matches!(names, Value::Null) {
                continue;
            }
            let ext = rupal_installer::config::key_text(k);
            if site.extensions.get(&ext).is_none() {
                return Err(RecipeError::Data(format!("{ext} is not a theme or module")));
            }
            let allow: Option<Vec<String>> = match names {
                Value::Array(a) if !a.is_empty() => Some(
                    a.iter()
                        .filter_map(|(_, v)| v.as_str().map(str::to_owned))
                        .collect(),
                ),
                _ => None,
            };
            let mut ext_storage = RecipeStorage::new();
            add(
                &mut ext_storage,
                default_config(&ext, Collection::Install)?,
                None,
            );
            add(
                &mut ext_storage,
                default_config(&ext, Collection::Optional)?,
                None,
            );
            add(
                &mut out,
                ext_storage.into_iter().collect(),
                allow.as_deref(),
            );
        }
    }
    if c.strict == Strict::None {
        out.retain(|name, _| !active.contains(name));
    }
    Ok(out)
}

/// `RecipeOverrideConfigStorage(recipe storage, RecipeMultipleModulesConfigStorage)`
/// as the sync source of a module install: the recipe's config.
#[must_use]
pub fn sync_source(recipe: &RecipeStorage) -> rupal_installer::SyncSource {
    rupal_installer::SyncSource {
        recipe: recipe.clone(),
        config_import: false,
    }
}
