//! The saves of the overview and delete forms: `ConfigurableLanguage::delete()`
//! with its `preDelete()`/`postDelete()`, the `configurable_language_delete`
//! hooks of node and block (their crates do not depend on language, so they
//! run here when the module is enabled) and of other modules through
//! [`LanguageDeletedRegistration`] (locale), and `postSave()`'s
//! `updateUrlPrefixes()` and `ConfigSubscriber::onConfigSave()` of a new
//! default language for the overview.

use rupal_database::{Connection, args};
use rupal_page::PageError;
use rupal_page::controller::RequestServices;
use rupal_php_compat::{PhpArray, Value};

use crate::language::LanguageList;

/// The future of a [`LanguageDeletedRegistration`] callback.
pub type LanguageDeletedFuture<'a> =
    std::pin::Pin<Box<dyn std::future::Future<Output = Result<(), PageError>> + Send + 'a>>;

/// What the delete form gives a reacting module.
pub struct LanguageDeleted<'a> {
    /// The request services.
    pub services: &'a RequestServices,
    /// The deleted language.
    pub langcode: &'a str,
    /// The languages after the delete (`getLanguages()`).
    pub languages: &'a LanguageList,
    /// The site root (relative file paths).
    pub site_root: &'a std::path::Path,
}

impl std::fmt::Debug for LanguageDeleted<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LanguageDeleted")
            .field("langcode", &self.langcode)
            .finish_non_exhaustive()
    }
}

/// A module's `configurable_language_delete` hook.
#[derive(Debug)]
pub struct LanguageDeletedRegistration {
    /// The module (only enabled modules run).
    pub module: &'static str,
    /// The reaction.
    pub callback: for<'a> fn(&'a LanguageDeleted<'a>) -> LanguageDeletedFuture<'a>,
}

inventory::collect!(LanguageDeletedRegistration);

fn err(e: impl std::fmt::Display) -> rupal_form::FormError {
    rupal_form::FormError::Logic(e.to_string())
}

/// The `language.entity.*` objects and `system.site`.
async fn language_list(
    storage: &rupal_config::DatabaseStorage<'_>,
) -> rupal_form::Result<LanguageList> {
    let mut objects = std::collections::BTreeMap::new();
    let mut names = storage
        .list_all("", "language.entity.")
        .await
        .map_err(err)?;
    names.push("system.site".into());
    for name in names {
        if let Some(Value::Array(a)) = storage.read("", &name).await.map_err(err)? {
            objects.insert(name, a);
        }
    }
    Ok(LanguageList::from_config(&objects))
}

/// `ConfigurableLanguage::updateUrlPrefixes()`: a prefix for each
/// configurable language without one (empty for the default language);
/// the config is saved even when nothing changed, like PHP's.
///
/// # Errors
///
/// A config error.
pub async fn update_url_prefixes(
    storage: &rupal_config::DatabaseStorage<'_>,
    factory: &rupal_config::ConfigFactory<'_>,
) -> rupal_form::Result<()> {
    let list = language_list(storage).await?;
    let mut negotiation = factory
        .get_editable("language.negotiation")
        .await
        .map_err(err)?;
    let mut prefixes = negotiation
        .get("url.prefixes")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    for l in list.configurable() {
        if rupal_render::markup::php_empty(prefixes.get(l.id.as_str()).unwrap_or(&Value::Null)) {
            let prefix = if l.id == list.default_id() {
                String::new()
            } else {
                l.id.clone()
            };
            prefixes.insert(l.id.as_str(), Value::str(&prefix));
        }
    }
    negotiation
        .set("url.prefixes", Value::Array(prefixes))
        .map_err(err)?;
    negotiation.save().await.map_err(err)
}

/// `DraggableListBuilderTrait::submitForm()` + `LanguageListBuilder::submitForm()`:
/// each configurable language whose weight changed is saved (with
/// `postSave()`: the locked weights and the URL prefixes), then a new
/// default language (`system.site:default_langcode`, with
/// `ConfigSubscriber::onConfigSave()`'s prefixes of the old and the new
/// default) and the locked weights again. `weights` are the submitted
/// `languages[<id>][weight]` values.
///
/// # Errors
///
/// A config error.
pub async fn save_overview(
    conn: &Connection,
    weights: &[(String, String)],
    new_default: &str,
) -> rupal_form::Result<()> {
    let storage = rupal_config::DatabaseStorage::cached(conn);
    let factory = rupal_config::ConfigFactory::new(&storage);
    let before = language_list(&storage).await?;
    let t_language = rupal_config::entity::core_config_entity_type("configurable_language")
        .ok_or_else(|| err("no configurable_language type"))?;
    let entities = rupal_config::entity::ConfigEntityStorage::new(t_language, &factory);
    for (id, weight) in weights {
        // `$this->entities`: the configurable languages of `load()`.
        let Some(l) = before.configurable().find(|l| &l.id == id) else {
            continue;
        };
        // `$this->getWeight($entity) != $value['weight']` (loose: the
        // weight select submits a numeric string).
        let w = weight.trim().parse::<i64>().unwrap_or(0);
        if w == l.weight {
            continue;
        }
        let Some(mut entity) = entities.load_override_free(id).await.map_err(err)? else {
            continue;
        };
        // setWeight(): the schema casts the string to an integer.
        entity.set("weight", Value::Int(w));
        entities.save(&mut entity).await.map_err(err)?;
        rupal_page::config_entity::invalidate(conn, &["config:configurable_language_list".into()])
            .await
            .map_err(err)?;
        // postSave().
        crate::add::update_locked_language_weights(&storage, &factory).await?;
        update_url_prefixes(&storage, &factory).await?;
    }
    let old_default = before.default_id().to_owned();
    if new_default != old_default {
        let mut site = factory.get_editable("system.site").await.map_err(err)?;
        site.set("default_langcode", Value::str(new_default))
            .map_err(err)?;
        site.save().await.map_err(err)?;
        // ConfigSubscriber::onConfigSave().
        if storage
            .read("", &format!("language.entity.{new_default}"))
            .await
            .map_err(err)?
            .is_some()
        {
            let mut negotiation = factory
                .get_editable("language.negotiation")
                .await
                .map_err(err)?;
            let prefixes = negotiation
                .get("url.prefixes")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let empty =
                |k: &str| rupal_render::markup::php_empty(prefixes.get(k).unwrap_or(&Value::Null));
            let mut changed = false;
            let mut new_prefixes = prefixes.clone();
            if empty(&old_default) {
                new_prefixes.insert(old_default.as_str(), Value::str(&old_default));
                changed = true;
            }
            if empty(new_default) {
                new_prefixes.insert(new_default, Value::str(""));
                changed = true;
            }
            if changed {
                negotiation
                    .set("url.prefixes", Value::Array(new_prefixes))
                    .map_err(err)?;
                negotiation.save().await.map_err(err)?;
            }
        }
    }
    crate::add::update_locked_language_weights(&storage, &factory).await
}

/// `ConfigurableLanguage::delete()` of `langcode` from the delete form: the
/// dependent configuration (`ConfigEntityBase::preDelete()`; its fixes are
/// not ported: such a language answers 501), the config object with its
/// overrides in every language collection
/// (`LanguageConfigFactoryOverride::onConfigDelete()`), the list cache tag,
/// `postDelete()` (the locked weights, the URL prefix and domain) and the
/// `configurable_language_delete` hooks of block, the registered modules
/// and node, in module order.
///
/// # Errors
///
/// Dependent configuration (`NotImplemented`), a config or database error.
pub async fn delete_language(
    services: &RequestServices,
    langcode: &str,
    modules: &[String],
    site_root: &std::path::Path,
) -> rupal_form::Result<()> {
    let conn = services.conn.as_ref();
    let name = format!("language.entity.{langcode}");
    let dependents = rupal_page::config_entity::dependents(conn, &name)
        .await
        .map_err(err)?;
    if !dependents.is_empty() {
        return Err(rupal_form::FormError::NotImplemented(format!(
            "deleting {name} with dependent configuration ({})",
            dependents.join(", ")
        )));
    }
    let storage = rupal_config::DatabaseStorage::cached(conn);
    let factory = rupal_config::ConfigFactory::new(&storage);
    let mut config = factory.get_editable(&name).await.map_err(err)?;
    if !config.is_new() {
        config.delete().await.map_err(err)?;
    }
    // onConfigDelete(): the overrides of the object in each language.
    let mut tags = vec!["config:configurable_language_list".to_owned()];
    for collection in storage.all_collection_names().await.map_err(err)? {
        if collection.starts_with("language.")
            && storage.delete(&collection, &name).await.map_err(err)?
        {
            tags.push(format!("config:{name}"));
        }
    }
    tags.dedup();
    rupal_page::config_entity::invalidate(conn, &tags)
        .await
        .map_err(err)?;
    // postDelete().
    crate::add::update_locked_language_weights(&storage, &factory).await?;
    let mut negotiation = factory
        .get_editable("language.negotiation")
        .await
        .map_err(err)?;
    for key in ["url.prefixes", "url.domains"] {
        if let Some(Value::Array(mut a)) = negotiation.get(key).cloned() {
            a.remove(langcode);
            negotiation.set(key, Value::Array(a)).map_err(err)?;
        }
    }
    negotiation.save().await.map_err(err)?;
    let languages = language_list(&storage).await?;
    let enabled = |m: &str| modules.iter().any(|x| x == m);
    // BlockHooks::configurableLanguageDelete().
    if enabled("block") {
        remove_block_visibility(conn, &storage, &factory, langcode).await?;
    }
    let deleted = LanguageDeleted {
        services,
        langcode,
        languages: &languages,
        site_root,
    };
    for r in inventory::iter::<LanguageDeletedRegistration> {
        if enabled(r.module) {
            (r.callback)(&deleted)
                .await
                .map_err(|e| rupal_form::FormError::Logic(e.to_string()))?;
        }
    }
    // NodeEntityHooks::configurableLanguageDelete(): clearRevisionsLanguage()
    // (the language is not the default one: the form refuses that).
    if enabled("node") && langcode != languages.default_id() {
        conn.query(
            "UPDATE {node_revision} SET [langcode] = 'und' WHERE [langcode] = :l",
            &args![":l" => langcode],
        )
        .await
        .map_err(err)?;
    }
    Ok(())
}

/// `BlockHooks::configurableLanguageDelete()`: the language leaves the
/// `language` visibility condition of every block; a condition left with
/// its defaults (no language, not negated) is dropped by
/// `ConditionPluginCollection::getConfiguration()`, and with it the
/// `language` module dependency of a block whose plugin is not language's.
async fn remove_block_visibility(
    conn: &Connection,
    storage: &rupal_config::DatabaseStorage<'_>,
    factory: &rupal_config::ConfigFactory<'_>,
    langcode: &str,
) -> rupal_form::Result<()> {
    let mut saved = false;
    for name in storage.list_all("", "block.block.").await.map_err(err)? {
        let mut block = factory.get_editable(&name).await.map_err(err)?;
        let Some(Value::Array(mut visibility)) = block.get("visibility").cloned() else {
            continue;
        };
        let Some(Value::Array(mut condition)) = visibility.get("language").cloned() else {
            continue;
        };
        let Some(Value::Array(mut codes)) = condition.get("langcodes").cloned() else {
            continue;
        };
        if codes.remove(langcode).is_none() {
            continue;
        }
        let negate = condition
            .get("negate")
            .is_some_and(|v| !rupal_render::markup::php_empty(v));
        if codes.is_empty() && !negate {
            visibility.remove("language");
            let plugin = block
                .get("plugin")
                .map(rupal_page::context::php_text)
                .unwrap_or_default();
            if !plugin.starts_with("language_block") {
                let modules = block
                    .get("dependencies.module")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                let mut kept = PhpArray::new();
                for (_, m) in modules.iter() {
                    if rupal_page::context::php_text(m) != "language" {
                        kept.push(m.clone());
                    }
                }
                block
                    .set("dependencies.module", Value::Array(kept))
                    .map_err(err)?;
            }
        } else {
            condition.insert("langcodes", Value::Array(codes));
            visibility.insert("language", Value::Array(condition));
        }
        block
            .set("visibility", Value::Array(visibility))
            .map_err(err)?;
        block.save().await.map_err(err)?;
        saved = true;
    }
    if saved {
        rupal_page::config_entity::invalidate(conn, &["config:block_list".into()])
            .await
            .map_err(err)?;
    }
    Ok(())
}
