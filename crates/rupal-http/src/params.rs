//! Parameter conversion (`ParamConversionEnhancer` with `paramconverter.entity`),
//! first version: only the check that the entity exists.
//!
//! Drupal converts each route parameter with a converter before the access
//! checks; a failed conversion (`ParamNotConvertedException`) is a 404.
//! Parameters come from the route's `parameters` option, or (like
//! `EntityResolverManager`, simplified) from a path variable whose name is a
//! known entity type ID. Rupal has no entity storage in the HTTP layer yet,
//! so it only checks that the row (content entity) or the config object
//! (config entity) exists; `entity_revision:<type>` checks that the revision
//! exists, `menu_link_plugin` that the `menu_tree` row exists. Other converters (`tempstore`, ...) and unknown entity types are
//! "not implemented".

use rupal_database::{Connection, args};
use rupal_php_compat::PhpArray;
use rupal_routing::Route;

/// Content entity types: base table and ID column.
const CONTENT: &[(&str, &str, &str)] = &[
    ("node", "node", "nid"),
    ("user", "users", "uid"),
    ("taxonomy_term", "taxonomy_term_data", "tid"),
    ("block_content", "block_content", "id"),
    ("comment", "comment", "cid"),
    ("media", "media", "mid"),
    ("file", "file_managed", "fid"),
    ("menu_link_content", "menu_link_content", "id"),
    ("path_alias", "path_alias", "id"),
];

/// `EntityConverter::convert()` as a load (`$storage->load($value)`) for the
/// entity types whose pages load the entity anyway (node, term, user,
/// media), when the request has the persistent entity cache: the load fills the memory cache that the
/// access check, title and view read next, instead of one more statement.
/// `None`: check with a `SELECT 1` (other entity types, no persistent
/// cache, a load error).
async fn loaded_exists(
    conn: &rupal_database::Connection,
    entity_type: &str,
    id: i64,
) -> Option<bool> {
    if !matches!(entity_type, "node" | "taxonomy_term" | "user" | "media")
        || !rupal_entity::persistent_cache::enabled(conn).await
    {
        return None;
    }
    let t = rupal_entity::entity_type::entity_type(entity_type)?;
    // The field definitions and the entity with one cache read.
    rupal_entity::persistent_cache::prefetch(conn, entity_type, &[id]).await;
    let storage = rupal_entity::sql::SqlContentEntityStorage::new(conn, t)
        .await
        .ok()?;
    storage.load(id).await.ok().map(|v| v.is_some())
}

/// Config entity types: config prefix.
const CONFIG: &[(&str, &str)] = &[
    ("node_type", "node.type"),
    ("field_config", "field.field"),
    ("user_role", "user.role"),
    ("taxonomy_vocabulary", "taxonomy.vocabulary"),
    ("block", "block.block"),
    ("block_content_type", "block_content.type"),
    ("view", "views.view"),
    ("menu", "system.menu"),
    ("image_style", "image.style"),
    ("filter_format", "filter.format"),
    ("editor", "editor.editor"),
    ("date_format", "core.date_format"),
    ("action", "system.action"),
    ("comment_type", "comment.type"),
    ("media_type", "media.type"),
    ("workflow", "workflows.workflow"),
    ("contact_form", "contact.form"),
    ("search_page", "search.page"),
    ("shortcut_set", "shortcut.set"),
    ("entity_view_mode", "core.entity_view_mode"),
    ("entity_form_mode", "core.entity_form_mode"),
    ("responsive_image_style", "responsive_image.styles"),
];

/// Why a parameter was not converted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParamError {
    /// The entity does not exist (`ParamNotConvertedException`: 404).
    NotFound(String),
    /// The converter is not ported (the parameter type).
    NotImplemented(String),
}

/// Converts (checks) the parameters of a matched route.
///
/// # Errors
///
/// [`ParamError`] for a missing entity or a converter that Rupal does not
/// have. Database errors count as "not found" only when the table is
/// missing; other errors are returned as not implemented with the message.
pub async fn convert(conn: &Connection, route: &Route, raw: &PhpArray) -> Result<(), ParamError> {
    let explicit = route.parameters();
    for (key, value) in raw.iter() {
        let name = String::from_utf8_lossy(&key.to_php_string()).into_owned();
        let value = crate::access::php_text(value);
        let kind = match explicit.iter().find(|p| p.name == name) {
            Some(p) => match p.kind {
                Some(k) => k.to_owned(),
                None => continue,
            },
            None if CONTENT.iter().any(|(t, _, _)| *t == name)
                || CONFIG.iter().any(|(t, _)| *t == name) =>
            {
                format!("entity:{name}")
            }
            None => continue,
        };
        // EntityConverter: `entity:{entity_type}` takes the entity type from
        // another parameter (`comment.reply`).
        let kind = match kind
            .strip_prefix("entity:{")
            .and_then(|k| k.strip_suffix('}'))
        {
            Some(other) => match raw.get(other) {
                Some(v) => format!("entity:{}", crate::access::php_text(v)),
                None => return Err(ParamError::NotImplemented(kind)),
            },
            None => kind,
        };
        // LanguageConverter (`type: language`): `getLanguage($value)`.
        if kind == "language" {
            let found = rupal_config::DatabaseStorage::new(conn)
                .exists("", &format!("language.entity.{value}"))
                .await
                .map_err(|e| ParamError::NotImplemented(format!("{kind}: {e}")))?;
            if !found {
                return Err(ParamError::NotFound(name));
            }
            continue;
        }
        // EntityRevisionParamConverter (`entity_revision:<type>`):
        // `loadRevision($value)`; a missing revision is a 404.
        if let Some(entity_type) = kind.strip_prefix("entity_revision:") {
            let Some(t) = rupal_entity::entity_type::entity_type(entity_type)
                .filter(|t| t.revisionable && t.revision_table.is_some())
            else {
                return Err(ParamError::NotImplemented(kind));
            };
            let (Some(table), Some(rev_key)) = (t.revision_table, t.key("revision")) else {
                return Err(ParamError::NotImplemented(kind));
            };
            let numeric = !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit());
            let found = numeric
                && conn
                    .fetch_field(
                        &format!("SELECT 1 FROM {{{table}}} WHERE [{rev_key}] = :id"),
                        &args![":id" => value.parse::<i64>().unwrap_or(-1)],
                    )
                    .await
                    .map_err(|e| ParamError::NotImplemented(format!("{kind}: {e}")))?
                    .is_some();
            if !found {
                return Err(ParamError::NotFound(name));
            }
            continue;
        }
        // MenuLinkPluginConverter: `createInstance($value)` of the menu link
        // manager, a definition of the `menu_tree` table.
        if kind == "menu_link_plugin" {
            let found = conn
                .fetch_field(
                    "SELECT 1 FROM {menu_tree} WHERE [id] = :id",
                    &args![":id" => value.as_str()],
                )
                .await
                .map_err(|e| ParamError::NotImplemented(format!("{kind}: {e}")))?
                .is_some();
            if !found {
                return Err(ParamError::NotFound(name));
            }
            continue;
        }
        let Some(entity_type) = kind.strip_prefix("entity:") else {
            return Err(ParamError::NotImplemented(kind));
        };
        // The workspace content entity has a string ID.
        if entity_type == "workspace" {
            let found = rupal_entity::workspace_storage::load(conn, &value)
                .await
                .map_err(|e| ParamError::NotImplemented(format!("{kind}: {e}")))?
                .is_some();
            if !found {
                return Err(ParamError::NotFound(name));
            }
            continue;
        }
        if let Some((_, table, id)) = CONTENT.iter().find(|(t, _, _)| *t == entity_type) {
            let numeric = !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit());
            let found = numeric
                && match loaded_exists(conn, entity_type, value.parse::<i64>().unwrap_or(-1)).await
                {
                    Some(found) => found,
                    None => conn
                        .fetch_field(
                            &format!("SELECT 1 FROM {{{table}}} WHERE [{id}] = :id"),
                            &args![":id" => value.parse::<i64>().unwrap_or(-1)],
                        )
                        .await
                        .map_err(|e| ParamError::NotImplemented(format!("{kind}: {e}")))?
                        .is_some(),
                };
            if !found {
                return Err(ParamError::NotFound(name));
            }
        } else if let Some((_, prefix)) = CONFIG.iter().find(|(t, _)| *t == entity_type) {
            let storage = rupal_config::DatabaseStorage::new(conn);
            let found = storage
                .exists("", &format!("{prefix}.{value}"))
                .await
                .map_err(|e| ParamError::NotImplemented(format!("{kind}: {e}")))?;
            if !found {
                return Err(ParamError::NotFound(name));
            }
        } else {
            return Err(ParamError::NotImplemented(kind));
        }
    }
    Ok(())
}
