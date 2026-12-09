//! `EntityAutocompleteController::handleAutocomplete()` (route
//! `system.entity_autocomplete`,
//! `/entity_reference_autocomplete/{target_type}/{selection_handler}/{selection_settings_key}`):
//! the matches of the typed text `q` as JSON `[{"value": "Label (id)",
//! "label": "Label"}]` for the autocomplete client of Rupal's themes
//!.
//!
//! The selection settings come from the `entity_autocomplete` key/value
//! row of the key (PHP format; the element of a PHP or a Rupal form wrote
//! it), checked against the HMAC of the settings, target type and handler;
//! an unknown key or a wrong HMAC is 403 like PHP. `DefaultSelection::getReferenceableEntities()` for the
//! `default:<type>` handlers of `node`, `taxonomy_term` and `user`: label
//! `CONTAINS` (or `STARTS_WITH`) the typed text, the target bundles,
//! `match_limit` (default 10), published entities only except for user 1.
//! Other target types and handlers answer 501.

use std::borrow::Cow;

use rupal_cache::{CacheableMetadata, MaxAge};
use rupal_database::{Args, Driver, Value as DbValue, escape_like};
use rupal_page::api::{
    ApiController, ApiControllerDefinition, ApiFuture, ApiHandler, ApiRequest, ApiResponse,
};
use rupal_php_compat::Value;
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};

/// `Drupal\system\Controller\EntityAutocompleteController.handleAutocomplete`.
#[plugin(ApiController, id = "Drupal\\system\\Controller\\EntityAutocompleteController.handleAutocomplete", definition = ApiControllerDefinition {
    callable: Cow::Borrowed("\\Drupal\\system\\Controller\\EntityAutocompleteController::handleAutocomplete"),
})]
#[derive(Debug)]
pub struct EntityAutocomplete;

impl CreatePlugin<ApiController> for EntityAutocomplete {
    fn create(_args: CreateArgs<'_, ApiController>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

/// The table facts of a target type: data table, ID, label, bundle and
/// status columns.
fn table(
    target: &str,
) -> Option<(
    &'static str,
    &'static str,
    &'static str,
    Option<&'static str>,
)> {
    match target {
        "node" => Some(("node_field_data", "nid", "title", Some("type"))),
        "taxonomy_term" => Some(("taxonomy_term_field_data", "tid", "name", Some("vid"))),
        "user" => Some(("users_field_data", "uid", "name", None)),
        _ => None,
    }
}

/// `Tags::explode()`: the last tag of a comma-separated input, without
/// its quotes.
#[must_use]
pub fn last_tag(input: &str) -> String {
    let mut tags = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    for c in input.chars() {
        match c {
            '"' => quoted = !quoted,
            ',' if !quoted => tags.push(std::mem::take(&mut current)),
            _ => current.push(c),
        }
    }
    tags.push(current);
    tags.last().map(|t| t.trim().to_owned()).unwrap_or_default()
}

/// `Tags::encode()`: a label with a comma or a quote is quoted, its quotes
/// doubled.
#[must_use]
pub fn encode_tag(tag: &str) -> String {
    if tag.contains(',') || tag.contains('"') {
        format!("\"{}\"", tag.replace('"', "\"\""))
    } else {
        tag.to_owned()
    }
}

fn text(v: &Value) -> String {
    match v {
        Value::String(s) => String::from_utf8_lossy(s).into_owned(),
        Value::Int(i) => i.to_string(),
        _ => String::new(),
    }
}

/// PHP `hash_equals()`: a comparison whose time does not depend on where
/// the strings differ.
fn hash_equals(known: &[u8], user: &[u8]) -> bool {
    known.len() == user.len()
        && known
            .iter()
            .zip(user)
            .fold(0_u8, |acc, (a, b)| acc | (a ^ b))
            == 0
}

fn response(status: u16, body: String) -> ApiResponse {
    let mut cacheability = CacheableMetadata::new();
    cacheability.max_age = MaxAge::Seconds(0);
    ApiResponse {
        status,
        headers: vec![("content-type".into(), "application/json".into())],
        body,
        cacheability,
        routing_exception: false,
        cacheable_response: true,
    }
}

impl ApiHandler for EntityAutocomplete {
    fn handle<'a>(&'a self, request: &'a ApiRequest) -> ApiFuture<'a> {
        Box::pin(async move {
            let raw = |name: &str| {
                request
                    .request
                    .raw_parameters
                    .get(name)
                    .map(text)
                    .unwrap_or_default()
            };
            let (target, handler, key) = (
                raw("target_type"),
                raw("selection_handler"),
                raw("selection_settings_key"),
            );
            let typed = request.request.query.get("q").map(text).unwrap_or_default();
            let conn = &request.request.services.conn;
            // `$this->keyValue->get($selection_settings_key, FALSE)` and the
            // HMAC check of the settings, target type and handler.
            let stored = rupal_keyvalue::get_php(
                conn,
                rupal_form::entity_elements::SELECTION_SETTINGS_COLLECTION,
                &key,
            )
            .await
            .ok()
            .flatten();
            let Some(stored) = stored else {
                return response(403, "[]".into());
            };
            let hash = rupal_form::entity_elements::selection_settings_key(
                &stored,
                &target,
                &handler,
                &request.request.services.settings.hash_salt,
            );
            if !hash_equals(hash.as_bytes(), key.as_bytes()) {
                return response(403, "[]".into());
            }
            let settings = match stored {
                Value::Array(a) => a,
                _ => rupal_php_compat::PhpArray::new(),
            };
            let Some((data_table, id, label, bundle)) = table(&target)
                .filter(|_| handler == format!("default:{target}") || handler == "default")
            else {
                return response(
                    501,
                    format!(
                        "{{\"message\":\"entity autocomplete of {target} with {handler} is not ported\"}}"
                    ),
                );
            };
            let typed = last_tag(&typed).to_lowercase();
            if typed.is_empty() {
                return response(200, "[]".into());
            }
            let starts = settings.get("match_operator").map(text).as_deref() == Some("STARTS_WITH");
            let limit = settings
                .get("match_limit")
                .map(text)
                .and_then(|l| l.parse::<i64>().ok())
                .filter(|l| *l > 0)
                .unwrap_or(10);
            let (like, escape) = match conn.driver() {
                Driver::MySql => ("LIKE", " ESCAPE '\\\\'"),
                Driver::Sqlite => ("LIKE", " ESCAPE '\\'"),
                Driver::PgSql => ("ILIKE", ""),
            };
            let mut args = Args::new();
            let pattern = if starts {
                format!("{}%", escape_like(&typed))
            } else {
                format!("%{}%", escape_like(&typed))
            };
            args.add(":typed", pattern);
            let mut sql = format!(
                "SELECT [{id}], [{label}] FROM {{{data_table}}} WHERE [default_langcode] = 1 AND LOWER([{label}]) {like} :typed{escape}"
            );
            if target == "user" {
                sql.push_str(" AND [uid] > 0");
            }
            if request.account.uid != 1 {
                sql.push_str(" AND [status] = 1");
            }
            if let (Some(bundle), Some(Value::Array(bundles))) = (
                bundle,
                settings
                    .get("target_bundles")
                    .filter(|b| matches!(b, Value::Array(a) if !a.is_empty())),
            ) {
                let names: Vec<String> = bundles.iter().map(|(_, v)| text(v)).collect();
                let mut placeholders = Vec::new();
                for (i, n) in names.iter().enumerate() {
                    let p = format!(":b{i}");
                    args.add(p.clone(), n.clone());
                    placeholders.push(p);
                }
                sql.push_str(&format!(" AND [{bundle}] IN ({})", placeholders.join(", ")));
            }
            sql.push_str(&format!(" ORDER BY [{label}], [{id}] LIMIT {limit}"));
            let rows = match conn.fetch_all(&sql, &args).await {
                Ok(r) => r,
                Err(e) => {
                    return response(
                        500,
                        format!(
                            "{{\"message\":{}}}",
                            serde_json::Value::String(e.to_string())
                        ),
                    );
                }
            };
            let mut out = Vec::new();
            for row in rows {
                let eid = row
                    .get(id)
                    .and_then(DbValue::to_php_string)
                    .unwrap_or_default();
                let name = row
                    .get(label)
                    .and_then(DbValue::to_php_string)
                    .unwrap_or_default();
                out.push(serde_json::json!({
                    "value": encode_tag(&format!("{name} ({eid})")),
                    "label": rupal_component::html::escape(&name),
                }));
            }
            response(200, serde_json::Value::Array(out).to_string())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_explode_and_encode() {
        assert_eq!(last_tag("Rust, \"a, b\", Pe"), "Pe");
        assert_eq!(last_tag("\"a, b"), "a, b");
        assert_eq!(encode_tag("a, b (3)"), "\"a, b (3)\"");
        assert_eq!(encode_tag("Rust (1)"), "Rust (1)");
    }

    #[test]
    fn known_targets() {
        assert!(table("taxonomy_term").is_some());
        assert!(table("comment").is_none());
    }
}
