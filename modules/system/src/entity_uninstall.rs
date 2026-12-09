//! `PrepareModulesEntityUninstallForm` (`system.prepare_modules_entity_uninstall`,
//! `/admin/modules/uninstall/entity/{entity_type_id}`): the "Delete all <items>" step of the uninstall page. Its
//! access is `checkAccess()` (`_custom_access`: an entity type of an
//! enabled module); the form shows the ten newest labels (or the count) and
//! starts a batch that deletes the entities ten at a time through the
//! entity type's module ([`rupal_page::entity_delete`]); its end says "All
//! <items> have been deleted." and returns to the uninstall page.
//!
//! A config entity type lists its
//! config objects (`<config prefix>.*`, sorted by ID like the config entity
//! query) and deletes them through the type's
//! [`rupal_page::entity_delete::ConfigEntityDelete`]; a type without one
//! answers 501 in the batch.
//! The batch row is Rupal's (`rupal.batch`, see [`crate::batch`]).

use std::sync::Arc;

use async_trait::async_trait;
use rupal_form::php::{self, set, t};
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_keyvalue::{KeyValueStore, KeyValueStoreExpirable};
use rupal_page::admin_list::arr;
use rupal_page::controller::{ControllerRequest, ControllerResponse, RequestServices};
use rupal_page::custom_access::{AccessFuture, CustomAccess, CustomAccessArgs, CustomAccessCheck};
use rupal_page::{PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};
use rupal_routing::Url;
use serde_json::{Value as Json, json};

/// The `kind` of the batch rows.
pub const BATCH_KIND: &str = "entity_delete";

/// `getSingularLabel()` and `getPluralLabel()` of an entity type.
#[must_use]
pub fn singular_plural(entity_type: &str, label: &str) -> (String, String) {
    let pair = |s: &str, p: &str| (s.to_owned(), p.to_owned());
    match entity_type {
        "block_content" => pair("content block", "content blocks"),
        "comment" => pair("comment", "comments"),
        "content_moderation_state" => pair("content moderation state", "content moderation states"),
        "file" => pair("file", "files"),
        "media" => pair("media item", "media items"),
        "menu_link_content" => pair("custom menu link", "custom menu links"),
        "node" => pair("content item", "content items"),
        "path_alias" => pair("URL alias", "URL aliases"),
        "taxonomy_term" => pair("taxonomy term", "taxonomy terms"),
        "user" => pair("user", "users"),
        "action" => pair("action", "actions"),
        "user_role" => pair("role", "roles"),
        _ => {
            let lower = label.to_lowercase();
            (lower.clone(), format!("{lower} entities"))
        }
    }
}

/// The content entity type `id` of an enabled module.
fn content_type(
    id: &str,
    modules: &[String],
) -> Option<&'static rupal_entity::entity_type::EntityTypeDefinition> {
    rupal_entity::entity_type::entity_type(id)
        .filter(|t| t.provider == "core" || modules.iter().any(|m| m == t.provider))
}

/// `EntityTypeManager::hasDefinition()`: a content or config entity type
/// of an enabled module.
fn has_definition(id: &str, modules: &[String]) -> bool {
    content_type(id, modules).is_some()
        || rupal_config::entity::core_config_entity_type(id)
            .is_some_and(|t| t.provider() == "core" || modules.iter().any(|m| m == t.provider()))
}

fn check_access<'a>(args: &'a CustomAccessArgs<'a>) -> AccessFuture<'a> {
    Box::pin(async move {
        let id = args
            .raw_parameters
            .get("entity_type_id")
            .map(php::to_str)
            .unwrap_or_default();
        Ok(CustomAccess::allowed_if(has_definition(&id, args.modules)))
    })
}

inventory::submit! {
    CustomAccessCheck {
        callable: "\\Drupal\\system\\Form\\PrepareModulesEntityUninstallForm::checkAccess",
        module: "system",
        check: check_access,
    }
}

/// The table and columns of an entity type's count and labels.
fn table(
    t: &rupal_entity::entity_type::EntityTypeDefinition,
) -> (&'static str, &'static str, bool) {
    let id = t.key("id").unwrap_or("id");
    match t.data_table {
        Some(data) => (data, id, true),
        None => (t.base_table, id, false),
    }
}

async fn count(
    conn: &rupal_database::Connection,
    t: &rupal_entity::entity_type::EntityTypeDefinition,
) -> Result<i64, rupal_database::Error> {
    let (table, id, data) = table(t);
    let sql = if data {
        format!("SELECT COUNT(DISTINCT [{id}]) FROM {{{table}}}")
    } else {
        format!("SELECT COUNT(*) FROM {{{table}}}")
    };
    Ok(conn
        .fetch_field(&sql, &rupal_database::Args::new())
        .await?
        .and_then(|v| v.as_i64())
        .unwrap_or(0))
}

/// The IDs in `order`, at most `limit`.
async fn ids(
    conn: &rupal_database::Connection,
    t: &rupal_entity::entity_type::EntityTypeDefinition,
    order: &str,
    limit: i64,
) -> Result<Vec<i64>, rupal_database::Error> {
    let (table, id, data) = table(t);
    let sql = if data {
        format!("SELECT DISTINCT [{id}] FROM {{{table}}} ORDER BY [{id}] {order} LIMIT {limit}")
    } else {
        format!("SELECT [{id}] FROM {{{table}}} ORDER BY [{id}] {order} LIMIT {limit}")
    };
    Ok(conn
        .fetch_all(&sql, &rupal_database::Args::new())
        .await?
        .iter()
        .filter_map(|r| r.get(id).and_then(rupal_database::Value::as_i64))
        .collect())
}

/// The labels of the ten newest entities (`label` key).
async fn recent_labels(
    conn: &rupal_database::Connection,
    t: &rupal_entity::entity_type::EntityTypeDefinition,
) -> Result<Option<Vec<String>>, rupal_database::Error> {
    let Some(label) = t.key("label") else {
        return Ok(None);
    };
    let (table, id, data) = table(t);
    let filter = if data {
        " WHERE [default_langcode] = 1"
    } else {
        ""
    };
    let rows = conn
        .fetch_all(
            &format!("SELECT [{label}] FROM {{{table}}}{filter} ORDER BY [{id}] DESC LIMIT 10"),
            &rupal_database::Args::new(),
        )
        .await?;
    Ok(Some(
        rows.iter()
            .map(|r| {
                r.get(label)
                    .and_then(rupal_database::Value::to_php_string)
                    .unwrap_or_default()
            })
            .collect(),
    ))
}

/// The config entity type `id` of an enabled module.
fn config_type(id: &str, modules: &[String]) -> Option<rupal_config::entity::ConfigEntityType> {
    rupal_config::entity::core_config_entity_type(id)
        .filter(|t| t.provider() == "core" || modules.iter().any(|m| m == t.provider()))
}

/// The IDs and labels of the config entities of a type, sorted by ID
/// (the config entity query's `sort()` compares the strings).
///
/// # Errors
///
/// A config error.
pub async fn config_entities(
    conn: &rupal_database::Connection,
    t: &rupal_config::entity::ConfigEntityType,
) -> Result<Vec<(String, Option<String>)>, String> {
    let storage = rupal_config::DatabaseStorage::cached(conn);
    let prefix = t.config_prefix().map_err(|e| e.to_string())?;
    let names = storage
        .list_all("", &format!("{prefix}."))
        .await
        .map_err(|e| e.to_string())?;
    let id_key = t.key("id").unwrap_or("id").to_owned();
    let label_key = t.key("label").map(str::to_owned);
    let mut out = Vec::new();
    for (_, data) in storage
        .read_multiple("", &names)
        .await
        .map_err(|e| e.to_string())?
    {
        let Value::Array(data) = data else { continue };
        let id = data
            .get(id_key.as_str())
            .map(php::to_str)
            .unwrap_or_default();
        let label = label_key
            .as_deref()
            .and_then(|k| data.get(k))
            .map(php::to_str);
        out.push((id, label));
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(out)
}

/// The form.
#[derive(Debug, Clone)]
pub struct PrepareModulesEntityUninstallForm {
    entity_type: String,
    singular: String,
    plural: String,
    count: i64,
    labels: Option<Vec<String>>,
    services: RequestServices,
}

impl PrepareModulesEntityUninstallForm {
    fn question(&self) -> Value {
        t(
            "Are you sure you want to delete all @entity_type_plural?",
            &[("@entity_type_plural", Value::str(&self.plural))],
        )
    }
}

fn plural(count: i64, singular: &str, plural: &str, args: &[(&str, Value)]) -> Value {
    let mut all: Vec<(&str, Value)> = args.to_vec();
    all.push(("@count", Value::Int(count)));
    if count == 1 {
        t(singular, &all)
    } else {
        t(plural, &all)
    }
}

#[async_trait]
impl FormInterface for PrepareModulesEntityUninstallForm {
    fn form_id(&self) -> String {
        "system_prepare_modules_entity_uninstall".into()
    }

    async fn build_form(
        &self,
        form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let cancel = Url::from_route("system.modules_uninstall", PhpArray::new(), PhpArray::new());
        let mut form = rupal_page::config_entity::confirm_form(
            form,
            self.question(),
            t(
                "Delete all @entity_type_plural",
                &[("@entity_type_plural", Value::str(&self.plural))],
            ),
            &cancel,
        );
        set(
            &mut form,
            "entity_type_id",
            Value::Array(arr(&[
                ("#type", Value::str("value")),
                ("#value", Value::str(&self.entity_type)),
            ])),
        );
        let names = [
            ("@entity_type_singular", Value::str(&self.singular)),
            ("@entity_type_plural", Value::str(&self.plural)),
        ];
        if self.count == 0 {
            set(
                &mut form,
                "total",
                Value::Array(arr(&[(
                    "#markup",
                    t(
                        "There are 0 @entity_type_plural to delete.",
                        &[("@entity_type_plural", Value::str(&self.plural))],
                    ),
                )])),
            );
        } else if let Some(labels) = self.labels.as_ref().filter(|l| !l.is_empty()) {
            let mut items = PhpArray::new();
            for l in labels {
                items.push(Value::str(l));
            }
            set(
                &mut form,
                "recent_entity_labels",
                Value::Array(arr(&[
                    ("#theme", Value::str("item_list")),
                    ("#items", Value::Array(items)),
                ])),
            );
            let more = self.count - i64::try_from(labels.len()).unwrap_or(0);
            set(
                &mut form,
                "total",
                Value::Array(arr(&[
                    (
                        "#markup",
                        plural(
                            more,
                            "And <strong>@count</strong> more @entity_type_singular.",
                            "And <strong>@count</strong> more @entity_type_plural.",
                            &names,
                        ),
                    ),
                    ("#access", Value::Bool(more > 0)),
                ])),
            );
        } else {
            set(
                &mut form,
                "total",
                Value::Array(arr(&[(
                    "#markup",
                    plural(
                        self.count,
                        "This will delete <strong>@count</strong> @entity_type_singular.",
                        "This will delete <strong>@count</strong> @entity_type_plural.",
                        &names,
                    ),
                )])),
            );
        }
        form.insert(
            "description",
            Value::Array(arr(&[
                (
                    "#markup",
                    t(
                        "This action cannot be undone.<br />Make a backup of your database if you want to be able to restore these items.",
                        &[],
                    ),
                ),
                ("#prefix", Value::str("<p>")),
                ("#suffix", Value::str("</p>")),
                ("#weight", Value::Int(5)),
            ])),
        );
        // Only show the delete button if there are entities to delete.
        if let Some(Value::Array(actions)) = form.get_mut("actions")
            && let Some(Value::Array(submit)) = actions.get_mut("submit")
        {
            submit.insert("#access", Value::Bool(self.count > 0));
        }
        Ok(form)
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let mut url = crate::batch::create(
            &self.services,
            json!({
                "kind": BATCH_KIND,
                "data": {
                    "entity_type": self.entity_type,
                    "plural": self.plural,
                },
            }),
        )
        .await
        .map_err(|e| rupal_form::FormError::Database(e.to_string()))?;
        // batch_process(): a `RedirectResponse` (302) to the batch page.
        url.options.insert("absolute", Value::Bool(true));
        let location = ctx.url.as_ref().and_then(|f| f(&url)).unwrap_or_default();
        state.response = Some(rupal_form::FormResponse {
            status: 302,
            content: String::new(),
            location: Some(location),
            ..Default::default()
        });
        Ok(())
    }
}

async fn page(
    ctx: &PageContext,
    request: &Arc<ControllerRequest>,
) -> Result<ControllerResponse, PageError> {
    let id = ctx
        .request
        .raw_parameter("entity_type_id")
        .unwrap_or_default()
        .to_owned();
    if !has_definition(&id, &ctx.modules) {
        return Err(PageError::NotFound);
    }
    let conn = &request.services.conn;
    let setup = |e: rupal_database::Error| PageError::Setup(e.to_string());
    let (singular, plural, count, labels) = if let Some(t_) = content_type(&id, &ctx.modules) {
        let (singular, plural) = singular_plural(&id, t_.label);
        let count = count(conn, t_).await.map_err(setup)?;
        let labels = if count > 0 {
            recent_labels(conn, t_).await.map_err(setup)?
        } else {
            None
        };
        (singular, plural, count, labels)
    } else {
        let t_ = config_type(&id, &ctx.modules).ok_or(PageError::NotFound)?;
        let (singular, plural) = singular_plural(&id, t_.label());
        let all = config_entities(conn, &t_).await.map_err(PageError::Setup)?;
        let count = i64::try_from(all.len()).unwrap_or(i64::MAX);
        // The ten last IDs (`sort(id, DESC)->pager(10)`), when the type has
        // a label key.
        let labels = (count > 0 && t_.key("label").is_some()).then(|| {
            all.iter()
                .rev()
                .take(10)
                .map(|(_, l)| l.clone().unwrap_or_default())
                .collect()
        });
        (singular, plural, count, labels)
    };
    let form = PrepareModulesEntityUninstallForm {
        entity_type: id,
        singular,
        plural,
        count,
        labels,
        services: request.services.clone(),
    };
    let title = form.question();
    rupal_page::form::form_page(&form, ctx, request, Some(title)).await
}

rupal_page::request_controller!(
    /// `system.prepare_modules_entity_uninstall`.
    PrepareModulesEntityUninstallController,
    "Drupal\\system\\Form\\PrepareModulesEntityUninstallForm",
    |ctx, request| { page(ctx, request).await }
);

/// One page of the batch (`deleteContentEntities()` and
/// `moduleBatchFinished()`).
///
/// # Errors
///
/// [`PageError::NotImplemented`] for an entity type without a delete
/// registration; database errors.
pub async fn batch_step(
    ctx: &PageContext,
    request: &ControllerRequest,
    id: &str,
    mut batch: Json,
    op: &str,
    messenger: &dyn rupal_form::Messenger,
) -> Result<ControllerResponse, PageError> {
    let services = &request.services;
    let setup = |e: String| PageError::Setup(e);
    let entity_type = batch["data"]["entity_type"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    let plural = batch["data"]["plural"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    let title = t(
        "Deleting @entity_type_plural",
        &[("@entity_type_plural", Value::str(&plural))],
    );
    let kv = crate::batch::store(services);
    match op {
        "start" | "" => {
            crate::batch::progress(ctx, id, "do_nojs", title, t("Initializing.", &[]), 0)
        }
        "do_nojs" if rupal_entity::entity_type::entity_type(&entity_type).is_none() => {
            let t_ = rupal_config::entity::core_config_entity_type(&entity_type)
                .ok_or_else(|| setup(format!("no entity type {entity_type}")))?;
            let delete = rupal_page::entity_delete::find_config(&entity_type).ok_or_else(|| {
                PageError::NotImplemented(format!(
                    "deleting {entity_type} config entities (no delete of the config entity type in Rupal)"
                ))
            })?;
            let conn = &services.conn;
            let len = |all: &[(String, Option<String>)]| i64::try_from(all.len()).unwrap_or(0);
            let all = config_entities(conn, &t_).await.map_err(setup)?;
            if batch["max"].is_null() {
                batch["max"] = json!(len(&all));
                batch["progress"] = json!(0);
            }
            let max = batch["max"].as_i64().unwrap_or(0);
            let chunk: Vec<String> = all.iter().take(10).map(|(i, _)| i.clone()).collect();
            for eid in &chunk {
                (delete.delete)(ctx, request, eid).await.map_err(setup)?;
            }
            let progress = max - len(&config_entities(conn, &t_).await.map_err(setup)?);
            batch["progress"] = json!(progress);
            let finished = chunk.is_empty() || progress == max;
            step_end(ctx, id, &kv, &batch, title, (max, progress), finished).await
        }
        "do_nojs" => {
            let t_ = rupal_entity::entity_type::entity_type(&entity_type)
                .ok_or_else(|| setup(format!("no entity type {entity_type}")))?;
            let delete = rupal_page::entity_delete::find(&entity_type).ok_or_else(|| {
                PageError::NotImplemented(format!(
                    "deleting {entity_type} entities (no delete of the entity type in Rupal)"
                ))
            })?;
            let conn = &services.conn;
            let db = |e: rupal_database::Error| setup(e.to_string());
            if batch["max"].is_null() {
                batch["max"] = json!(count(conn, t_).await.map_err(db)?);
                batch["progress"] = json!(0);
            }
            let max = batch["max"].as_i64().unwrap_or(0);
            let started = std::time::Instant::now();
            let mut finished = false;
            while !finished && started.elapsed() < std::time::Duration::from_secs(1) {
                let chunk = ids(conn, t_, "ASC", 10).await.map_err(db)?;
                for eid in &chunk {
                    (delete.delete)(ctx, request, *eid).await.map_err(setup)?;
                }
                let left = count(conn, t_).await.map_err(db)?;
                let progress = max - left;
                batch["progress"] = json!(progress);
                finished = chunk.is_empty() || progress == max;
            }
            let progress = batch["progress"].as_i64().unwrap_or(0);
            step_end(ctx, id, &kv, &batch, title, (max, progress), finished).await
        }
        "finished" => {
            messenger.add_message(
                t(
                    "All @entity_type_plural have been deleted.",
                    &[("@entity_type_plural", Value::str(&plural))],
                ),
                "status",
            );
            kv.delete(id).await.map_err(|e| setup(e.to_string()))?;
            crate::batch::redirect(ctx, request, "system.modules_uninstall")
        }
        _ => Err(PageError::NotFound),
    }
}

/// Stores the batch and answers the progress page of a `do_nojs` step
/// (`(max, progress)`).
async fn step_end(
    ctx: &PageContext,
    id: &str,
    kv: &rupal_keyvalue::DatabaseStorageExpirable,
    batch: &Json,
    title: Value,
    (max, progress): (i64, i64),
    finished: bool,
) -> Result<ControllerResponse, PageError> {
    kv.set_with_expire(id, batch, crate::batch::EXPIRE)
        .await
        .map_err(|e| PageError::Setup(e.to_string()))?;
    let percentage = if max > 0 {
        (100 * progress + max / 2) / max
    } else {
        100
    };
    let message = t(
        "Deleting items... Completed @percentage% (@current of @total).",
        &[
            ("@percentage", Value::Int(percentage)),
            ("@current", Value::Int(progress)),
            ("@total", Value::Int(max)),
        ],
    );
    let next = if finished { "finished" } else { "do_nojs" };
    crate::batch::progress(ctx, id, next, title, message, percentage)
}

/// `ConfigEntityStorage::delete()` of an action (`Action` has no delete
/// side effects; dependent configuration is refused by
/// [`rupal_page::config_entity::delete`]).
fn delete_action<'a>(
    _ctx: &'a PageContext,
    request: &'a ControllerRequest,
    id: &'a str,
) -> rupal_page::entity_delete::DeleteFuture<'a> {
    Box::pin(rupal_page::config_entity::delete(
        &request.services.conn,
        "action",
        id,
    ))
}

/// `ConfigEntityStorage::delete()` of a date format: the config and its
/// list tag, then `DateFormat::getCacheTagsToInvalidate()` (`rendered`).
fn delete_date_format<'a>(
    _ctx: &'a PageContext,
    request: &'a ControllerRequest,
    id: &'a str,
) -> rupal_page::entity_delete::DeleteFuture<'a> {
    Box::pin(async move {
        let conn = &request.services.conn;
        rupal_page::config_entity::delete(conn, "date_format", id).await?;
        rupal_page::config_entity::invalidate(conn, &["rendered".to_owned()]).await
    })
}

inventory::submit! {
    rupal_page::entity_delete::ConfigEntityDelete {
        entity_type: "action",
        delete: delete_action,
    }
}

inventory::submit! {
    rupal_page::entity_delete::ConfigEntityDelete {
        entity_type: "date_format",
        delete: delete_date_format,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_of_entity_types() {
        assert_eq!(
            singular_plural("node", "Content"),
            ("content item".to_owned(), "content items".to_owned())
        );
        assert_eq!(
            singular_plural("rupal_test", "Rupal Test"),
            ("rupal test".to_owned(), "rupal test entities".to_owned())
        );
        let modules = vec!["node".to_owned()];
        assert!(has_definition("node", &modules));
        assert!(!has_definition("nope", &modules));
        assert!(!has_definition("media", &modules));
    }

    #[test]
    fn config_entity_types_and_their_registrations() {
        let modules = vec!["system".to_owned(), "user".to_owned()];
        assert!(config_type("action", &modules).is_some());
        assert!(config_type("date_format", &modules).is_some());
        assert!(config_type("image_style", &modules).is_none());
        assert_eq!(
            singular_plural("user_role", "Role"),
            ("role".to_owned(), "roles".to_owned())
        );
        assert_eq!(
            singular_plural("date_format", "Date format"),
            ("date format".to_owned(), "date format entities".to_owned())
        );
        for id in ["action", "date_format"] {
            assert!(rupal_page::entity_delete::find_config(id).is_some(), "{id}");
        }
        assert!(rupal_page::entity_delete::find("path_alias").is_some());
        assert!(rupal_page::entity_delete::find_config("image_style").is_none());
    }
}
