//! `resourceVersion`:
//! `ResourceVersionRouteEnhancer`, `VersionNegotiator` (`VersionById`,
//! `VersionByRel`) and the revision part of `EntityAccessChecker`.
//!
//! Without content moderation the default revision of a node is also its
//! latest one, so `rel:latest-version` is the loaded default revision and
//! `rel:working-copy` the highest revision ID (the same one). A collection
//! with `rel:working-copy` lists the default revisions (gap: pending
//! revisions need content moderation, which Rupal does not have).

use rupal_database::Value as DbValue;
use rupal_entity::sql::SqlContentEntityStorage;
use rupal_php_compat::{PhpArray, Value};

use crate::document::JsonApiError;
use crate::resource::{Entity, Env};
use crate::resource_type::{Kind, ResourceType};

/// `ResourceVersionRouteEnhancer::RESOURCE_VERSION_QUERY_PARAMETER`.
pub const PARAMETER: &str = "resourceVersion";

fn parameter(query: &PhpArray) -> Option<String> {
    query
        .get(PARAMETER)
        .and_then(rupal_typed_data::php::to_string)
}

/// `VERSION_IDENTIFIER_VALIDATOR`:
/// `/^[a-z]+[a-z_]*[a-z]+:[a-zA-Z0-9\-]+(:[a-zA-Z0-9\-]+)*$/`.
fn is_valid_identifier(v: &str) -> bool {
    let Some((name, rest)) = v.split_once(':') else {
        return false;
    };
    let n = name.as_bytes();
    n.len() >= 2
        && n[0].is_ascii_lowercase()
        && n[n.len() - 1].is_ascii_lowercase()
        && n.iter().all(|c| c.is_ascii_lowercase() || *c == b'_')
        && rest.split(':').all(|seg| {
            !seg.is_empty() && seg.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
        })
}

/// The 501 of a resource type that is not versionable.
fn not_versionable() -> JsonApiError {
    JsonApiError::routing(
        501,
        "Resource versioning is not yet supported for this resource type.",
    )
}

/// The enhancer's checks of a collection request.
///
/// # Errors
///
/// PHP's 400/501 routing errors.
pub fn check_collection(rt: &ResourceType, query: &PhpArray) -> Result<(), JsonApiError> {
    let Some(v) = parameter(query) else {
        return Ok(());
    };
    if !rt.versionable() {
        return Err(not_versionable());
    }
    if !is_valid_identifier(&v) {
        return Err(JsonApiError::routing(
            400,
            format!("A resource version identifier was provided in an invalid format: `{v}`"),
        ));
    }
    let latest = "rel:latest-version";
    let working = "rel:working-copy";
    if query.get("filter").is_some() && v != latest {
        return Err(JsonApiError::routing(
            501,
            "JSON:API does not support filtering on revisions other than the latest version because a secure Drupal core API does not yet exist to do so.",
        ));
    }
    if v != latest && v != working {
        return Err(JsonApiError::routing(
            400,
            format!(
                "Collection resources only support the following resource version identifiers: {latest}, {working}"
            ),
        ));
    }
    Ok(())
}

/// The requested revision of `entity` and whether it is not the default
/// revision.
///
/// # Errors
///
/// PHP's 400/404/501 routing errors.
pub async fn negotiate(
    env: &Env<'_>,
    rt: &ResourceType,
    entity: Entity,
    query: &PhpArray,
) -> Result<(Entity, bool), JsonApiError> {
    let Some(v) = parameter(query) else {
        return Ok((entity, false));
    };
    if !rt.versionable() {
        return Err(not_versionable());
    }
    if !is_valid_identifier(&v) {
        return Err(JsonApiError::routing(
            400,
            format!("A resource version identifier was provided in an invalid format: `{v}`"),
        ));
    }
    let (Kind::Content(t), Entity::Content(e)) = (&rt.kind, &entity) else {
        return Err(not_versionable());
    };
    let invalid = || {
        JsonApiError::routing(
            400,
            format!("An invalid resource version identifier, `{v}`, was provided."),
        )
    };
    let not_found = || {
        JsonApiError::routing(
            404,
            format!("The requested version, identified by `{v}`, could not be found."),
        )
    };
    let id = e.id().ok_or_else(not_found)?;
    let default_vid = e.revision_id();
    let (name, arg) = v.split_once(':').ok_or_else(invalid)?;
    let vid = match (name, arg) {
        ("id", arg) => arg.parse::<i64>().map_err(|_| invalid())?,
        ("rel", "latest-version") => return Ok((entity, false)),
        ("rel", "working-copy") => {
            let (Some(table), Some(rev_key), Some(id_key)) =
                (t.revision_table, t.key("revision"), t.key("id"))
            else {
                return Err(not_found());
            };
            env.conn
                .fetch_field(
                    &format!("SELECT MAX([{rev_key}]) FROM {{{table}}} WHERE [{id_key}] = :id"),
                    &rupal_database::args![":id" => id],
                )
                .await
                .map_err(|e| JsonApiError::new(500, e.to_string()))?
                .as_ref()
                .and_then(DbValue::as_i64)
                .ok_or_else(not_found)?
        }
        _ => return Err(invalid()),
    };
    if Some(vid) == default_vid {
        return Ok((entity, false));
    }
    let storage = SqlContentEntityStorage::new(env.conn, t)
        .await
        .map_err(|e| JsonApiError::new(500, e.to_string()))?;
    let revision = storage
        .load_revision_entity(vid)
        .await
        .map_err(|e| JsonApiError::new(500, e.to_string()))?
        .ok_or_else(not_found)?;
    if revision.id() != Some(id) {
        return Err(not_found());
    }
    Ok((Entity::Content(Box::new(revision)), true))
}

/// `checkRevisionViewAccess()`: `view` and `view all revisions`; the 403
/// names the version first.
///
/// # Errors
///
/// The 403 of the resource.
pub async fn check_revision_access(
    env: &mut Env<'_>,
    rt: &ResourceType,
    entity: &Entity,
) -> Result<(), JsonApiError> {
    let Entity::Content(e) = entity else {
        return Ok(());
    };
    let (view, revisions) = {
        let ctx = env.ctx();
        let view = rupal_entity::access::access(&ctx, e, "view", &env.account)
            .await
            .map_err(|e| JsonApiError::new(500, e.to_string()))?;
        let revisions = rupal_entity::access::access(&ctx, e, "view all revisions", &env.account)
            .await
            .map_err(|e| JsonApiError::new(500, e.to_string()))?;
        (view, revisions)
    };
    let access = view.and_if(&revisions);
    env.cacheability = env.cacheability.merge(access.cacheability());
    if access.is_allowed() {
        return Ok(());
    }
    let reason = format!(
        "The user does not have access to the requested version. {}",
        access.reason().unwrap_or_default()
    );
    let uuid = e
        .get_value("uuid", "value")
        .and_then(DbValue::to_php_string)
        .unwrap_or_default();
    let mut err = JsonApiError::new(
        403,
        format!(
            "The current user is not allowed to GET the selected resource. {}",
            reason.trim()
        ),
    );
    err.pointer = Some("/data".into());
    err.extra.via = Some(format!("{}/jsonapi/{}/{uuid}", env.base, rt.path));
    Err(err)
}

/// `buildLinksFromEntity()` of a non-default revision: the
/// `latest-version` link before `self` and `working-copy`.
#[must_use]
pub fn with_latest_version_link(v: Value) -> Value {
    let Value::Array(mut o) = v else {
        return v;
    };
    let Some(Value::Array(links)) = o.get("links").cloned() else {
        return Value::Array(o);
    };
    let base = links
        .get("working-copy")
        .and_then(|l| l.get("href"))
        .and_then(Value::as_str)
        .and_then(|h| h.split_once('?'))
        .map(|(b, _)| b.to_owned());
    let Some(base) = base else {
        return Value::Array(o);
    };
    let mut out = PhpArray::new();
    out.insert(
        "latest-version",
        crate::document::href(&format!("{base}?resourceVersion=rel%3Alatest-version")),
    );
    for (k, v) in links.iter() {
        out.insert(k.clone(), v.clone());
    }
    o.insert("links", Value::Array(out));
    Value::Array(o)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_identifiers_follow_the_php_pattern() {
        for ok in [
            "id:1",
            "rel:latest-version",
            "rel:working-copy",
            "ab:x:y",
            "a_b:1",
        ] {
            assert!(is_valid_identifier(ok), "{ok}");
        }
        for bad in [
            "foo", "a:1", "id:", "id:1.5", "Id:1", "_a:1", "id:a b", "id::1",
        ] {
            assert!(!is_valid_identifier(bad), "{bad}");
        }
    }
}
