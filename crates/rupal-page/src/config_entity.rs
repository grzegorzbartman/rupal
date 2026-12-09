//! Saving and deleting config entities of core types from admin forms:
//! `EntityStorageBase::save()`/`delete()` with the list
//! cache tag, `EntityDeleteForm` of a config entity, and the `watchdog` row
//! of a form ([`LogContext`]).

use std::sync::Arc;

use rupal_php_compat::{PhpArray, Value};
use rupal_routing::Url;

use crate::PageContext;
use crate::admin_list::{arr, list};

/// `EntityStorageBase::save()` of a config entity of a core type: the
/// `ConfigEntityStorage::save()` (UUID, `ConfigEntityBase` defaults, base
/// dependencies), then `invalidateTagsOnSave()`: the list tag
/// `config:<type>_list` (the entity's own `config:<name>` tag is
/// invalidated by `Config::save()`). Returns the saved values.
///
/// # Errors
///
/// An unknown type, a config or database error.
pub async fn save(
    conn: &rupal_database::Connection,
    type_id: &str,
    values: PhpArray,
    langcode: &str,
    is_new: bool,
) -> Result<PhpArray, String> {
    let t = rupal_config::entity::core_config_entity_type(type_id)
        .ok_or_else(|| format!("no config entity type {type_id}"))?;
    // Config holds scalars and arrays only: a `t()` result (a `Markup`
    // object) would be serialized as an object that neither PHP nor Rupal
    // can read back.
    if let Some(path) = object_path(&values, "") {
        return Err(format!(
            "{type_id}: an object at {path} (use the string, not the markup)"
        ));
    }
    let storage = rupal_config::DatabaseStorage::cached(conn);
    let factory = rupal_config::ConfigFactory::new(&storage);
    let entities = rupal_config::entity::ConfigEntityStorage::new(t.clone(), &factory);
    let mut entity = if is_new {
        rupal_config::entity::ConfigEntity::create(&t, values, langcode)
    } else {
        rupal_config::entity::ConfigEntity::from_values(&t, values)
    };
    entities
        .save(&mut entity)
        .await
        .map_err(|e| e.to_string())?;
    invalidate(conn, &[format!("config:{type_id}_list")]).await?;
    Ok(entity.values().clone())
}

/// The key path of the first object in a value tree.
fn object_path(a: &PhpArray, prefix: &str) -> Option<String> {
    for (k, v) in a.iter() {
        let path = format!("{prefix}{}", rupal_form::php::key_str(k));
        match v {
            Value::Object(_) => return Some(path),
            Value::Array(c) => {
                if let Some(p) = object_path(c, &format!("{path}.")) {
                    return Some(p);
                }
            }
            _ => {}
        }
    }
    None
}

/// `Cache::invalidateTags()`.
///
/// # Errors
///
/// A database error.
pub async fn invalidate(conn: &rupal_database::Connection, tags: &[String]) -> Result<(), String> {
    rupal_cache::invalidate_tags_now(conn, tags)
        .await
        .map_err(|e| format!("cache tags: {e}"))
}

/// The config entities that depend on the config object `name`.
///
/// # Errors
///
/// A config or database error.
pub async fn dependents(
    conn: &rupal_database::Connection,
    name: &str,
) -> Result<Vec<String>, String> {
    let storage = rupal_config::DatabaseStorage::cached(conn);
    let factory = rupal_config::ConfigFactory::new(&storage);
    let mut manager = rupal_config::entity::ConfigDependencyManager::from_factory(&factory)
        .await
        .map_err(|e| e.to_string())?;
    Ok(manager.get_dependent_entities("config", name))
}

/// What a [`DependencyRemoval`] needs from the site.
#[derive(Debug, Clone, Default)]
pub struct RemovalContext {
    /// `LanguageManager::isMultilingual()` (more than one configurable
    /// language).
    pub multilingual: bool,
}

/// `ConfigEntityInterface::onDependencyRemoval()` of a config entity type
/// that can fix itself, registered with
/// `inventory::submit!` by the crate of the type's module:
/// `ConfigManager::getConfigEntitiesToChangeOnDependencyRemoval()` calls it
/// for a dependent of a config object that is deleted. A dependent without
/// a registration cannot be fixed in Rupal (its caller answers 501).
pub struct DependencyRemoval {
    /// The config prefix with its dot (`views.view.`).
    pub config_prefix: &'static str,
    /// The config entity type ID (`view`): the key of the form's list.
    pub entity_type: &'static str,
    /// The entity type label (`View`): the title of the form's list.
    pub type_label: &'static str,
    /// The fix: `data` without the removed config names (`removed`, the
    /// deleted object and the dependents deleted with it), its
    /// dependencies recalculated and its `preSave()` applied; `None` when
    /// the entity cannot be fixed this way (its caller answers 501).
    pub on_dependency_removal: fn(&PhpArray, &[String], &RemovalContext) -> Option<PhpArray>,
    /// The cache tags that a save invalidates besides `config:<name>`
    /// (the list tag, ...).
    pub tags: &'static [&'static str],
}

impl std::fmt::Debug for DependencyRemoval {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DependencyRemoval")
            .field("config_prefix", &self.config_prefix)
            .finish_non_exhaustive()
    }
}

inventory::collect!(DependencyRemoval);

/// The [`DependencyRemoval`] of the config object `name`.
#[must_use]
pub fn dependency_removal(name: &str) -> Option<&'static DependencyRemoval> {
    inventory::iter::<DependencyRemoval>
        .into_iter()
        .find(|d| name.starts_with(d.config_prefix))
}

/// True when `data` still depends on one of `removed` (`dependencies.config`
/// or `dependencies.enforced.config`): the fix did not remove the
/// dependency, so `ConfigManager` deletes the entity.
#[must_use]
pub fn still_depends(data: &PhpArray, removed: &[String]) -> bool {
    let deps = data.get("dependencies");
    [
        deps.and_then(|d| d.get("config")),
        deps.and_then(|d| d.get("enforced"))
            .and_then(|e| e.get("config")),
    ]
    .into_iter()
    .flatten()
    .filter_map(Value::as_array)
    .any(|list| {
        list.iter()
            .any(|(_, v)| v.as_str().is_some_and(|s| removed.iter().any(|r| r == s)))
    })
}

/// The config name of an entity (`<config prefix>.<id>`).
///
/// # Errors
///
/// An unknown type.
pub fn config_name(type_id: &str, id: &str) -> Result<String, String> {
    let t = rupal_config::entity::core_config_entity_type(type_id)
        .ok_or_else(|| format!("no config entity type {type_id}"))?;
    let prefix = t.config_prefix().map_err(|e| e.to_string())?;
    Ok(format!("{prefix}.{id}"))
}

/// `EntityStorageBase::delete()` of a config entity of a core type, with
/// the list tag. A config entity that other configuration depends on is
/// refused: `ConfigEntityBase::preDelete()`'s dependency removal
/// (`onDependencyRemoval()` of the dependents) is not ported.
///
/// # Errors
///
/// Dependents, a config or database error.
pub async fn delete(
    conn: &rupal_database::Connection,
    type_id: &str,
    id: &str,
) -> Result<(), String> {
    let name = config_name(type_id, id)?;
    let deps = dependents(conn, &name).await?;
    if !deps.is_empty() {
        return Err(format!(
            "{name} has dependent configuration ({}): deleting it is not ported to Rupal",
            deps.join(", ")
        ));
    }
    let storage = rupal_config::DatabaseStorage::cached(conn);
    let factory = rupal_config::ConfigFactory::new(&storage);
    let mut config = factory
        .get_editable(&name)
        .await
        .map_err(|e| e.to_string())?;
    if !config.is_new() {
        config.delete().await.map_err(|e| e.to_string())?;
    }
    invalidate(conn, &[format!("config:{type_id}_list")]).await
}

/// What a `watchdog` row of a form needs from the request.
#[derive(Debug, Clone)]
pub struct LogContext {
    /// Whether dblog is enabled (else nothing is written).
    pub dblog: bool,
    /// The user ID.
    pub uid: u64,
    /// `http://<host><request URI>`.
    pub request_uri: String,
    /// The client IP.
    pub ip: String,
    /// The request time.
    pub time: i64,
}

impl LogContext {
    /// The log context of a request.
    #[must_use]
    pub fn of(ctx: &PageContext, request: &crate::controller::ControllerRequest) -> Self {
        Self {
            dblog: ctx.module_exists("dblog"),
            uid: ctx.account.uid,
            request_uri: format!(
                "http://{}{}",
                crate::form::http_host(ctx),
                request.request_uri
            ),
            ip: request.client_ip.clone(),
            time: request.services.time.request_time(),
        }
    }

    /// Writes one row of `channel`.
    pub async fn log(
        &self,
        conn: &Arc<rupal_database::Connection>,
        level: rupal_logger::RfcLogLevel,
        channel: &str,
        message: &str,
        placeholders: &[(&str, String)],
        link: &str,
    ) {
        let vars: Vec<(String, rupal_logger::LogValue)> = placeholders
            .iter()
            .map(|(k, v)| ((*k).to_owned(), rupal_logger::LogValue::Str(v.clone())))
            .collect();
        self.log_values(conn, level, channel, message, &vars, link)
            .await;
    }

    /// Writes one row of `channel` with typed placeholder values (a
    /// `TranslatableMarkup` such as `getSingularLabel()` of a type with a
    /// `label_singular`).
    pub async fn log_values(
        &self,
        conn: &Arc<rupal_database::Connection>,
        level: rupal_logger::RfcLogLevel,
        channel: &str,
        message: &str,
        vars: &[(String, rupal_logger::LogValue)],
        link: &str,
    ) {
        if !self.dblog {
            return;
        }
        let log = rupal_logger::DbLog::new(Arc::clone(conn));
        let meta = rupal_logger::LogMeta {
            channel: channel.into(),
            link: link.into(),
            uid: i64::try_from(self.uid).unwrap_or(0),
            request_uri: self.request_uri.clone(),
            referer: String::new(),
            ip: self.ip.clone(),
            timestamp: self.time,
        };
        let _ = log.log(level, message, vars, &meta).await;
    }
}

/// The confirm form parts of `ConfirmFormBase::buildForm()`: title,
/// description, `confirm`, the confirm button and the cancel link.
#[must_use]
pub fn confirm_form(mut form: PhpArray, question: Value, button: Value, cancel: &Url) -> PhpArray {
    use rupal_form::php::t;
    form.insert("#title", question);
    form.insert(
        "#attributes",
        Value::Array(arr(&[("class", list(&["confirmation"]))])),
    );
    form.insert(
        "description",
        Value::Array(arr(&[("#markup", t("This action cannot be undone.", &[]))])),
    );
    form.insert(
        "confirm",
        Value::Array(arr(&[
            ("#type", Value::str("hidden")),
            ("#value", Value::Int(1)),
        ])),
    );
    form.insert("#theme", Value::str("confirm_form"));
    let mut actions = arr(&[("#type", Value::str("actions"))]);
    actions.insert(
        "submit",
        Value::Array(arr(&[
            ("#type", Value::str("submit")),
            ("#value", button),
            ("#button_type", Value::str("primary")),
        ])),
    );
    actions.insert(
        "cancel",
        Value::Array(arr(&[
            ("#type", Value::str("link")),
            ("#title", t("Cancel", &[])),
            (
                "#attributes",
                Value::Array(arr(&[("class", list(&["button", "dialog-cancel"]))])),
            ),
            ("#url", rupal_theme::values::url_value(cancel)),
        ])),
    );
    form.insert("actions", Value::Array(actions));
    form
}

/// `EntityDeleteForm` of a config entity of a core type: the question, "This
/// action cannot be undone.", Delete and Cancel; the submit deletes, says
/// "The @entity-type %label has been deleted.", logs it on the provider's
/// channel (`info`) and redirects to the collection.
#[derive(Debug, Clone)]
pub struct DeleteForm {
    /// The form ID (`<type>_delete_form`).
    pub form_id: String,
    /// The entity type ID (`date_format`).
    pub entity_type: String,
    /// The provider of the entity type (the log channel).
    pub provider: String,
    /// `getSingularLabel()` (`date format`).
    pub singular_label: String,
    /// The entity ID.
    pub id: String,
    /// The label.
    pub label: String,
    /// The collection route (cancel link and redirect).
    pub collection_route: String,
    /// The database.
    pub conn: Arc<rupal_database::Connection>,
    /// The log context of the request.
    pub log: LogContext,
}

#[async_trait::async_trait]
impl rupal_form::FormInterface for DeleteForm {
    fn form_id(&self) -> String {
        self.form_id.clone()
    }

    async fn build_form(
        &self,
        form: PhpArray,
        _state: &mut rupal_form::FormState,
        _ctx: &rupal_form::FormContext,
    ) -> rupal_form::Result<PhpArray> {
        use rupal_form::php::t;
        let cancel = Url::from_route(&self.collection_route, PhpArray::new(), PhpArray::new());
        Ok(confirm_form(
            form,
            t(
                "Are you sure you want to delete the @entity-type %label?",
                &[
                    ("@entity-type", Value::str(&self.singular_label)),
                    ("%label", Value::str(&self.label)),
                ],
            ),
            t("Delete", &[]),
            &cancel,
        ))
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut rupal_form::FormState,
        ctx: &rupal_form::FormContext,
    ) -> rupal_form::Result<()> {
        use rupal_form::php::t;
        delete(&self.conn, &self.entity_type, &self.id)
            .await
            .map_err(rupal_form::FormError::Database)?;
        ctx.messenger.add_message(
            t(
                "The @entity-type %label has been deleted.",
                &[
                    ("@entity-type", Value::str(&self.singular_label)),
                    ("%label", Value::str(&self.label)),
                ],
            ),
            "status",
        );
        self.log
            .log(
                &self.conn,
                rupal_logger::RfcLogLevel::Info,
                &self.provider,
                "The @entity-type %label has been deleted.",
                &[
                    ("@entity-type", self.singular_label.clone()),
                    ("%label", self.label.clone()),
                ],
                "",
            )
            .await;
        state.set_redirect(&self.collection_route, PhpArray::new());
        Ok(())
    }
}
