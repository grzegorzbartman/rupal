//! The write side of `EntityResource`:
//! `createIndividual()`, `patchIndividual()`, `deleteIndividual()`,
//! `addToRelationshipData()`, `replaceRelationshipData()` and
//! `removeFromRelationshipData()` for content entities.
//!
//! The route access requirements of PHP's write routes are checked here,
//! before the body is read, in PHP's order and with PHP's reasons
//! (`ReadOnlyModeMethodFilter` (405), `_entity_create_access` /
//! `_entity_access` / `_jsonapi_relationship_field_access`,
//! `_csrf_request_header_token`). Field edit access is checked for every
//! submitted field (`createIndividual()`, `checkPatchFieldAccess()`), and
//! validation violations of inaccessible fields are dropped
//! (`EntityValidationTrait::validate()`), so a write never changes a field
//! the user may not edit (security review S-03).

use rupal_access::AccessResult;
use rupal_cache::CacheableMetadata;
use rupal_database::Value as DbValue;
use rupal_entity::entity_type::EntityTypeDefinition;
use rupal_entity::save::{ContentEntity, SaveContext};
use rupal_entity::sql::{Item, SqlContentEntityStorage};
use rupal_page::api::{ApiRequest, ApiResponse};
use rupal_php_compat::{PhpArray, Value};
use rupal_session::AccountInterface;
use serde_json::Value as Json;

use crate::document::{self, JsonApiError, href};
use crate::resource::{Entity, Env, error_response, json_response};
use crate::resource_type::{Field, Kind, ResourceType};

/// Which write controller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WriteOp {
    /// `createIndividual()` (POST collection).
    Create,
    /// `patchIndividual()`.
    Patch,
    /// `deleteIndividual()`.
    Delete,
    /// `addToRelationshipData()` (POST relationship).
    RelationshipAdd,
    /// `replaceRelationshipData()` (PATCH relationship).
    RelationshipReplace,
    /// `removeFromRelationshipData()` (DELETE relationship).
    RelationshipRemove,
}

/// `CsrfRequestHeaderAccessCheck::TOKEN_KEY`.
const CSRF_TOKEN_KEY: &str = "X-CSRF-Token";

/// Handles one write request.
pub async fn handle(op: WriteOp, req: &ApiRequest) -> ApiResponse {
    match run(op, req).await {
        Ok(r) => r,
        Err(e) => error_response(req, &e),
    }
}

fn ierr(e: impl std::fmt::Display) -> JsonApiError {
    JsonApiError::new(500, e.to_string())
}

fn bad(detail: impl Into<String>) -> JsonApiError {
    JsonApiError::new(400, detail)
}

fn unprocessable(detail: impl Into<String>) -> JsonApiError {
    JsonApiError::new(422, detail)
}

/// `jsonapi.settings:read_only`.
pub(crate) async fn read_only(req: &ApiRequest) -> Result<bool, JsonApiError> {
    let storage = rupal_config::DatabaseStorage::cached(&req.request.services.conn);
    let data = storage.read("", "jsonapi.settings").await.map_err(ierr)?;
    Ok(data
        .as_ref()
        .and_then(|d| d.get("read_only"))
        .is_none_or(|v| !matches!(v, Value::Bool(false) | Value::Int(0))))
}

/// `CsrfRequestHeaderAccessCheck::access()` for an unsafe method: only an
/// authenticated user with a session cookie needs the token.
pub async fn csrf_access(req: &ApiRequest) -> Result<AccessResult, JsonApiError> {
    let has_session_cookie = req.request.header("cookie").is_some_and(|c| {
        c.split(';')
            .any(|p| p.trim_start().starts_with("SESS") || p.trim_start().starts_with("SSESS"))
    });
    if !(req.account.is_authenticated() && has_session_cookie) {
        return Ok(AccessResult::allowed());
    }
    let Some(token) = req.request.header(CSRF_TOKEN_KEY) else {
        return Ok(AccessResult::forbidden(Some(
            "X-CSRF-Token request header is missing",
        )));
    };
    let services = &req.request.services;
    let valid = services
        .csrf
        .validate(services.session.as_ref(), token, CSRF_TOKEN_KEY)
        .await
        .map_err(ierr)?;
    Ok(if valid {
        AccessResult::allowed()
    } else {
        AccessResult::forbidden(Some("X-CSRF-Token request header is invalid"))
    })
}

/// The 403 of a route access check (`AccessAwareRouter`): the reason is the
/// detail, the `via` link the request URI.
pub(crate) async fn route_denied(req: &ApiRequest, access: &AccessResult) -> JsonApiError {
    match challenge(req).await {
        Ok(Some(e)) => e,
        Ok(None) => JsonApiError::new(403, access.reason().unwrap_or_default()),
        Err(e) => e,
    }
}

/// `AuthenticationSubscriber::onExceptionSendChallenge()` of a route access
/// denial: a 401 with `WWW-Authenticate` when no
/// provider applies and the route accepts a challenge provider
/// (`basic_auth`).
///
/// # Errors
///
/// A database error.
pub async fn challenge(req: &ApiRequest) -> Result<Option<JsonApiError>, JsonApiError> {
    let header =
        rupal_page::auth::challenge(&req.request.services.conn, &req.request.headers, &req.route)
            .await
            .map_err(ierr)?;
    Ok(header.map(|h| {
        let mut e = JsonApiError::new(401, "No authentication credentials provided.");
        e.extra.headers.push(("www-authenticate".to_owned(), h));
        // `BasicAuth::challengeException()`'s cacheability: the realm is
        // the site name, and the 401 holds while the anonymous role has no
        // access.
        e.contexts = vec!["user.roles:anonymous".to_owned()];
        e.extra.tags = vec![
            "config:system.site".to_owned(),
            "config:user.role.anonymous".to_owned(),
        ];
        e
    }))
}

pub(crate) fn content_type(
    rt: &ResourceType,
) -> Result<&'static EntityTypeDefinition, JsonApiError> {
    match &rt.kind {
        Kind::Content(t) => Ok(t),
        Kind::Config(_) => Err(JsonApiError::new(405, "Config entities are read-only.")),
    }
}

fn uid(req: &ApiRequest) -> i64 {
    i64::try_from(req.account.id()).unwrap_or(0)
}

pub(crate) fn save_context(req: &ApiRequest) -> SaveContext<'_> {
    SaveContext {
        time: req.request.services.time.as_ref(),
        current_user: uid(req),
        default_langcode: "en",
    }
}

async fn run(op: WriteOp, req: &ApiRequest) -> Result<ApiResponse, JsonApiError> {
    // ReadOnlyModeMethodFilter: a routing exception (405) before access.
    if read_only(req).await? {
        let url = format!("{}/admin/config/services/jsonapi", req.scheme_and_http_host);
        let mut e = JsonApiError::routing(
            405,
            format!(
                "JSON:API is configured to accept only read operations. Site administrators can configure this at {url}."
            ),
        );
        e.extra.headers.push(("allow".to_owned(), "GET".to_owned()));
        return Err(e);
    }
    let mut env = crate::controller::env(req).await.map_err(ierr)?;
    let type_name = req
        .route
        .default("resource_type")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let Some(rt) = env.repo.get(&type_name).cloned() else {
        return Err(JsonApiError::new(404, "Unknown resource type."));
    };
    let t = content_type(&rt)?;
    // content_moderation: POST, PATCH and
    // DELETE of a moderated bundle are ported; the relationship routes of a
    // moderated bundle (a save of the entity without a test) answer 501.
    if !matches!(op, WriteOp::Create | WriteOp::Patch | WriteOp::Delete)
        && rupal_entity::access::moderation_workflow(&req.request.services.conn, t.id, &rt.bundle)
            .await
            .map_err(ierr)?
            .is_some()
    {
        return Err(JsonApiError::new(
            501,
            "not implemented: JSON:API relationship writes of a bundle moderated by content_moderation",
        ));
    }
    if op == WriteOp::Create {
        version_parameter(req, &rt)?;
        let access = rupal_entity::access::create_access(t, Some(&rt.bundle), &env.account)
            .and_if(&csrf_access(req).await?);
        if !access.is_allowed() {
            return Err(route_denied(req, &access).await);
        }
        return create(&mut env, req, &rt, t).await;
    }
    // The `{entity}` converter (a routing exception: 404).
    let uuid = req
        .request
        .raw_parameters
        .get("entity")
        .and_then(rupal_typed_data::php::to_string)
        .unwrap_or_default();
    let Some(Entity::Content(entity)) = env
        .load_by_uuid(&rt.entity_type_id, &uuid)
        .await
        .map_err(ierr)?
    else {
        return Err(JsonApiError::routing(
            404,
            format!(
                "The \"entity\" parameter was not converted for the path \"{}\" (route name: \"{}\")",
                req.route.path(),
                req.route_name
            ),
        ));
    };
    let entity = *entity;
    version_parameter(req, &rt)?;
    // The converter loads the entity of the bundle in the UUID, the
    // resource type of the route is the one PHP uses.
    match op {
        WriteOp::Patch | WriteOp::Delete => {
            let operation = if op == WriteOp::Patch {
                "update"
            } else {
                "delete"
            };
            let access = {
                let ctx = env.ctx();
                rupal_entity::access::access(&ctx, &entity, operation, &env.account)
                    .await
                    .map_err(ierr)?
            };
            let access = access.and_if(&csrf_access(req).await?);
            if !access.is_allowed() {
                return Err(route_denied(req, &access).await);
            }
            if op == WriteOp::Patch {
                patch(&mut env, req, &rt, t, entity).await
            } else {
                delete(req, t, &entity).await
            }
        }
        _ => {
            let related = req
                .route
                .default("related")
                .and_then(rupal_typed_data::php::to_string)
                .unwrap_or_default();
            let Some(field) = rt.public_field(&related).cloned() else {
                return Err(JsonApiError::new(404, "Unknown relationship."));
            };
            // RelationshipRouteAccessCheck (`edit`): entity update access
            // and field edit access.
            let (entity_access, field_access) = {
                let ctx = env.ctx();
                let e = rupal_entity::access::access(&ctx, &entity, "update", &env.account)
                    .await
                    .map_err(ierr)?;
                let f = rupal_entity::access::field_access(
                    &ctx,
                    t,
                    "edit",
                    &field.internal,
                    &env.account,
                    Some(&entity),
                )
                .await
                .map_err(ierr)?;
                (e, f)
            };
            let mut access = entity_access.and_if(&field_access);
            if !access.is_allowed() {
                let reason = "The current user is not allowed to edit this relationship.";
                let detailed = match access.reason().filter(|r| !r.is_empty()) {
                    Some(r) => format!("{reason} {r}"),
                    None => reason.to_owned(),
                };
                access.set_reason(&detailed);
            }
            let access = access.and_if(&csrf_access(req).await?);
            if !access.is_allowed() {
                return Err(route_denied(req, &access).await);
            }
            relationship(&mut env, req, op, &rt, t, entity, &field).await
        }
    }
}

/// `ResourceVersionRouteEnhancer` on a write request: a `resourceVersion`
/// query parameter is refused (routing errors, before access).
fn version_parameter(req: &ApiRequest, rt: &ResourceType) -> Result<(), JsonApiError> {
    if req.request.query.get(crate::revisions::PARAMETER).is_none() {
        return Ok(());
    }
    if !rt.versionable() {
        return Err(JsonApiError::routing(
            501,
            "Resource versioning is not yet supported for this resource type.",
        ));
    }
    Err(JsonApiError::routing(
        400,
        format!(
            "{} requests with a `{}` query parameter are not supported.",
            req.request.method,
            crate::revisions::PARAMETER
        ),
    ))
}

/// `deserialize()`: the decoded body (400 for an empty or malformed body).
fn decode_body(req: &ApiRequest, relationship: Option<&str>) -> Result<Json, JsonApiError> {
    let body = req.request.content.as_slice();
    if body.is_empty() {
        return Err(match relationship {
            Some(name) if req.request.method == "DELETE" => bad(format!(
                "You need to provide a body for DELETE operations on a relationship ({name})."
            )),
            _ => bad("Empty request body."),
        });
    }
    // json_decode()'s last error message (`JsonEncoder::decode()`).
    let decoded: Json = serde_json::from_slice(body).map_err(|e| {
        bad(if e.is_eof() || e.is_syntax() {
            "Syntax error"
        } else {
            "Malformed UTF-8 characters, possibly incorrectly encoded"
        })
    })?;
    Ok(decoded)
}

/// `Json::decode()` as a PHP value (objects are arrays with string keys).
fn json_to_php(j: &Json) -> Value {
    match j {
        Json::Null => Value::Null,
        Json::Bool(b) => Value::Bool(*b),
        Json::Number(n) => n
            .as_i64()
            .map(Value::Int)
            .unwrap_or_else(|| Value::Float(n.as_f64().unwrap_or(0.0))),
        Json::String(s) => Value::str(s),
        Json::Array(a) => {
            let mut out = PhpArray::new();
            for v in a {
                out.push(json_to_php(v));
            }
            Value::Array(out)
        }
        Json::Object(o) => {
            let mut out = PhpArray::new();
            for (k, v) in o {
                out.insert(k.as_str(), json_to_php(v));
            }
            Value::Array(out)
        }
    }
}

/// `Uuid::isValid()`.
fn uuid_is_valid(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 36
        && b.iter().enumerate().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => *c == b'-',
            _ => c.is_ascii_hexdigit(),
        })
}

/// `TimestampNormalizer::denormalize()`: an RFC 3339 date (or a number).
fn timestamp(v: &Json) -> Option<i64> {
    match v {
        Json::Number(n) => n.as_i64(),
        Json::String(s) => rfc3339(s).or_else(|| s.parse().ok()),
        _ => None,
    }
}

/// `Y-m-d\TH:i:sP` and `Y-m-d\TH:i:s.vP` (`TimestampNormalizer`'s allowed
/// formats) as a Unix timestamp.
pub fn rfc3339(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    if b.len() < 20
        || b[4] != b'-'
        || b[7] != b'-'
        || b[10] != b'T'
        || b[13] != b':'
        || b[16] != b':'
    {
        return None;
    }
    let num = |r: std::ops::Range<usize>| -> Option<i64> { s.get(r)?.parse().ok() };
    let (y, mo, d) = (num(0..4)?, num(5..7)?, num(8..10)?);
    let (h, mi, sec) = (num(11..13)?, num(14..16)?, num(17..19)?);
    let mut rest = s.get(19..)?;
    if let Some(frac) = rest.strip_prefix('.') {
        let digits = frac.bytes().take_while(u8::is_ascii_digit).count();
        rest = frac.get(digits..)?;
    }
    let offset = match rest {
        "Z" | "z" => 0,
        o if o.len() == 6
            && (o.starts_with('+') || o.starts_with('-'))
            && o.get(3..4) == Some(":") =>
        {
            let v =
                o.get(1..3)?.parse::<i64>().ok()? * 3600 + o.get(4..6)?.parse::<i64>().ok()? * 60;
            if o.starts_with('-') { -v } else { v }
        }
        _ => return None,
    };
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || h > 23 || mi > 59 || sec > 60 {
        return None;
    }
    // Days from the civil date (proleptic Gregorian calendar).
    let y2 = if mo <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let mp = (mo + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400 + h * 3600 + mi * 60 + sec - offset)
}

/// An attribute value as the PHP value of `$entity->set()`: typed values
/// of `FieldItemNormalizer::denormalize()` (timestamps from RFC 3339,
/// booleans as integers).
fn attribute_value(field: &Field, v: &Json) -> Value {
    let is_time = matches!(
        field.field_type.as_str(),
        "created" | "changed" | "timestamp"
    );
    let convert_item = |item: &Json| -> Value {
        match item {
            Json::Object(o) => {
                let mut out = PhpArray::new();
                for (k, pv) in o {
                    let pv = if is_time && k == "value" {
                        timestamp(pv).map_or_else(|| json_to_php(pv), Value::Int)
                    } else if let Json::Bool(b) = pv {
                        Value::Int(i64::from(*b))
                    } else {
                        json_to_php(pv)
                    };
                    out.insert(k.as_str(), pv);
                }
                Value::Array(out)
            }
            Json::Bool(b) => Value::Int(i64::from(*b)),
            other if is_time => timestamp(other).map_or_else(|| json_to_php(other), Value::Int),
            other => json_to_php(other),
        }
    };
    match v {
        Json::Array(list) => {
            let mut out = PhpArray::new();
            for item in list {
                out.push(convert_item(item));
            }
            Value::Array(out)
        }
        other => convert_item(other),
    }
}

/// What `JsonApiDocumentTopLevelNormalizer::denormalize()` and
/// `ContentEntityDenormalizer::prepareInput()` make of a document.
struct Parsed {
    /// Internal field name => PHP value for `create()`.
    values: Vec<(String, Value)>,
    /// The submitted fields: (member, internal name, public name), in
    /// document order (attributes first).
    submitted: Vec<(&'static str, String, String)>,
    /// `data.id`.
    id: Option<String>,
    /// The `path` attribute's alias (a computed field).
    alias: Option<String>,
    /// The submitted `path` item's `langcode` (`None`: no `path` attribute).
    path_langcode: Option<Value>,
}

/// Loads `uuid => id` of the entities of an entity type.
pub async fn ids_by_uuid(
    env: &Env<'_>,
    entity_type: &str,
    uuids: &[String],
) -> Result<Vec<(String, i64)>, JsonApiError> {
    let Some(t) = rupal_entity::entity_type::entity_type(entity_type) else {
        return Ok(Vec::new());
    };
    let id_key = t.key("id").unwrap_or("id");
    let uuid_key = t.key("uuid").unwrap_or("uuid");
    let mut out = Vec::new();
    for uuid in uuids {
        let id = env
            .conn
            .fetch_field(
                &format!(
                    "SELECT [{id_key}] FROM {{{}}} WHERE [{uuid_key}] = :uuid",
                    t.base_table
                ),
                &rupal_database::args![":uuid" => uuid.clone()],
            )
            .await
            .map_err(ierr)?;
        if let Some(id) = id.as_ref().and_then(DbValue::as_i64) {
            out.push((uuid.clone(), id));
        }
    }
    Ok(out)
}

/// `uuid => target_id` of content entities (integer IDs) or config
/// entities (`node_type`: the machine name), like PHP's
/// `loadByProperties([$uuid_key => $id_list])`.
///
/// # Errors
///
/// A database error.
pub async fn target_ids_by_uuid(
    env: &Env<'_>,
    entity_type: &str,
    uuids: &[String],
) -> Result<Vec<(String, Value)>, JsonApiError> {
    if rupal_entity::entity_type::entity_type(entity_type).is_some() {
        return Ok(ids_by_uuid(env, entity_type, uuids)
            .await?
            .into_iter()
            .map(|(u, id)| (u, Value::Int(id)))
            .collect());
    }
    // The config entity type's ID key (`type` of node types).
    let id_key = rupal_config::entity::core_config_entity_type(entity_type)
        .and_then(|c| c.key("id").map(str::to_owned))
        .unwrap_or_else(|| "id".to_owned());
    let mut out = Vec::new();
    for uuid in uuids {
        if let Some(Entity::Config(data)) =
            env.load_by_uuid(entity_type, uuid).await.map_err(ierr)?
            && let Some(id) = data.get(id_key.as_str()).cloned()
        {
            out.push((uuid.clone(), id));
        }
    }
    Ok(out)
}

fn str_of(v: Option<&Json>) -> String {
    match v {
        Some(Json::String(s)) => s.clone(),
        Some(Json::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

/// PHP `empty()` of a decoded JSON value.
fn json_empty(v: Option<&Json>) -> bool {
    match v {
        None | Some(Json::Null) => true,
        Some(Json::Bool(b)) => !b,
        Some(Json::String(s)) => s.is_empty() || s == "0",
        Some(Json::Number(n)) => n.as_f64() == Some(0.0),
        Some(Json::Array(a)) => a.is_empty(),
        Some(Json::Object(o)) => o.is_empty(),
    }
}

/// `denormalize()` of a whole document.
async fn parse_document(
    env: &Env<'_>,
    rt: &ResourceType,
    t: &EntityTypeDefinition,
    doc: &Json,
) -> Result<Parsed, JsonApiError> {
    // validateRequestBody().
    if !json_empty(doc.get("relationships")) {
        return Err(bad(
            "Found \"relationships\" within the document's top level. The \"relationships\" key must be within resource object.",
        ));
    }
    let data = doc.get("data").cloned().unwrap_or(Json::Null);
    if data.get("type").is_none_or(Json::is_null) {
        return Err(bad("Resource object must include a \"type\"."));
    }
    if let Some(id) = data.get("id").filter(|v| !v.is_null())
        && !uuid_is_valid(&str_of(Some(id)))
    {
        return Err(unprocessable(
            "IDs should be properly generated and formatted UUIDs as described in RFC 4122.",
        ));
    }
    let empty = serde_json::Map::new();
    let attributes = data
        .get("attributes")
        .and_then(Json::as_object)
        .unwrap_or(&empty);
    let relationships = data
        .get("relationships")
        .and_then(Json::as_object)
        .unwrap_or(&empty);
    let relationship_names = rt.relationship_names();
    let as_attributes: Vec<&str> = attributes
        .keys()
        .filter(|k| relationship_names.contains(k))
        .map(String::as_str)
        .collect();
    if !as_attributes.is_empty() {
        return Err(unprocessable(format!(
            "The following relationship fields were provided as attributes: [ {} ]",
            as_attributes.join(", ")
        )));
    }
    // Relationship identifiers => target IDs with their meta.
    let mut rel_values: Vec<(String, Value)> = Vec::new();
    for (name, rel) in relationships {
        let list: Vec<Json> = match rel.get("data") {
            Some(Json::Object(o)) if o.contains_key("type") && o.contains_key("id") => {
                vec![Json::Object(o.clone())]
            }
            Some(Json::Array(a)) => a.clone(),
            _ => Vec::new(),
        };
        if list.is_empty() {
            rel_values.push((name.clone(), Value::Array(PhpArray::new())));
            continue;
        }
        if json_empty(list[0].get("id")) {
            return Err(bad("No ID specified for related resource"));
        }
        if json_empty(list[0].get("type")) {
            return Err(bad("No type specified for related resource"));
        }
        let first_type = str_of(list[0].get("type"));
        let Some(target_rt) = env.repo.get(&first_type) else {
            return Err(bad(format!(
                "Invalid type specified for related resource: '{first_type}'"
            )));
        };
        let uuids: Vec<String> = list.iter().map(|i| str_of(i.get("id"))).collect();
        let map = target_ids_by_uuid(env, &target_rt.entity_type_id, &uuids).await?;
        let mut items = PhpArray::new();
        for (i, uuid) in uuids.iter().enumerate() {
            let Some((_, id)) = map.iter().find(|(u, _)| u == uuid) else {
                if uuid == "virtual" {
                    continue;
                }
                return Err(JsonApiError::new(
                    404,
                    format!(
                        "The resource identified by `{}:{uuid}` (given as a relationship item) could not be found.",
                        str_of(list[i].get("type"))
                    ),
                ));
            };
            let mut item = PhpArray::new();
            item.insert("target_id", id.clone());
            if let Some(Json::Object(meta)) = list[i].get("meta") {
                for (k, v) in meta {
                    if !k.starts_with("drupal_internal__") && !item.contains_key(k.as_str()) {
                        item.insert(k.as_str(), json_to_php(v));
                    }
                }
            }
            items.push(Value::Array(item));
        }
        rel_values.push((name.clone(), Value::Array(items)));
    }
    // ContentEntityDenormalizer::prepareInput().
    let bundle_key = t.key("bundle");
    let uuid_key = t.key("uuid").unwrap_or("uuid");
    let mut parsed = Parsed {
        values: Vec::new(),
        submitted: Vec::new(),
        id: data
            .get("id")
            .filter(|v| !json_empty(Some(v)))
            .map(|v| str_of(Some(v))),
        alias: None,
        path_langcode: None,
    };
    let members = attributes
        .iter()
        .map(|(k, v)| ("attributes", k, Some(v)))
        .chain(relationships.keys().map(|k| ("relationships", k, None)));
    for (member, public, value) in members {
        if rt.entity_type_id == "user" && public == "display_name" {
            continue;
        }
        let field = rt.fields.iter().find(|f| f.public == *public);
        let internal = field.map_or_else(|| public.clone(), |f| f.internal.clone());
        if let Some(f) = field
            && !f.enabled
            && Some(internal.as_str()) != bundle_key
            && internal != uuid_key
        {
            continue;
        }
        let Some(field) = field else {
            return Err(unprocessable(format!(
                "The attribute {internal} does not exist on the {} resource type.",
                rt.type_name
            )));
        };
        parsed
            .submitted
            .push((member, internal.clone(), public.clone()));
        let php = match value {
            Some(v) => {
                if internal == "path" {
                    parsed.alias = v.get("alias").and_then(Json::as_str).map(str::to_owned);
                    parsed.path_langcode = Some(v.get("langcode").map_or(Value::Null, json_to_php));
                }
                attribute_value(field, v)
            }
            None => rel_values
                .iter()
                .find(|(n, _)| n == public)
                .map_or(Value::Null, |(_, v)| v.clone()),
        };
        parsed.values.push((internal, php));
    }
    Ok(parsed)
}

/// `$entity_storage->create()` of a parsed document.
async fn create_entity(
    req: &ApiRequest,
    storage: &SqlContentEntityStorage<'_>,
    rt: &ResourceType,
    t: &EntityTypeDefinition,
    parsed: &Parsed,
) -> Result<ContentEntity, JsonApiError> {
    let mut values = parsed.values.clone();
    if let Some(k) = t.key("bundle") {
        values.retain(|(n, _)| n != k);
        values.push((k.to_owned(), Value::str(&rt.bundle)));
    }
    if let Some(id) = &parsed.id {
        let k = t.key("uuid").unwrap_or("uuid");
        values.retain(|(n, _)| n != k);
        values.push((k.to_owned(), Value::str(id)));
    }
    storage
        .create(&values, &save_context(req))
        .await
        .map_err(ierr)
}

/// `PlainTextOutput::renderFromHtml()`.
fn plain_text(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut in_tag = false;
    for c in html.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            c if !in_tag => out.push(c),
            _ => {}
        }
    }
    rupal_component::html::decode_entities(&out)
}

/// `$entity->validate()` with `filterByFieldAccess()` and, when given,
/// `filterByFields()`: `(field, property path, message)` in the validator's
/// order (an entity-level violation has an empty field).
///
/// # Errors
///
/// A database error or a validator that throws (500).
pub async fn violations(
    env: &Env<'_>,
    req: &ApiRequest,
    t: &'static EntityTypeDefinition,
    storage: &SqlContentEntityStorage<'_>,
    entity: &ContentEntity,
    field_names: Option<&[String]>,
) -> Result<Vec<(String, String, String)>, JsonApiError> {
    let venv = rupal_entity::validation::EntityValidationEnvironment::prepare(
        storage,
        entity,
        uid(req),
        "en",
    )
    .await
    .map_err(ierr)?;
    let report = rupal_entity::validation::validate_entity(storage, entity, &venv)
        .await
        .map_err(ierr)?
        .map_err(|e| ierr(e.0))?;
    let mut list: Vec<(String, String)> = report
        .violations
        .into_iter()
        .map(|v| (v.property_path, v.message))
        .collect();
    // content_moderation's `ModerationState` constraint on the computed
    // `moderation_state` field: after the
    // base fields, before the configurable ones.
    if field_names.is_none_or(|n| n.iter().any(|f| f == rupal_entity::save::MODERATION_STATE))
        && let Some(workflow) =
            rupal_entity::access::moderation_workflow(storage.connection(), t.id, &entity.bundle())
                .await
                .map_err(ierr)?
        && let Some(message) =
            rupal_entity::moderation::validate_state(storage.connection(), entity, &workflow, |p| {
                rupal_access::PermissionAccount::has_permission(&env.account, p)
            })
            .await
            .map_err(ierr)?
    {
        let at = list
            .iter()
            .position(|(path, _)| {
                let field = path.split('.').next().unwrap_or_default();
                field == "path" || (!field.is_empty() && t.base_field(field).is_none())
            })
            .unwrap_or(list.len());
        list.insert(
            at,
            (rupal_entity::save::MODERATION_STATE.to_owned(), message),
        );
    }
    let mut out = Vec::new();
    for (property_path, message) in list {
        let v = Violation {
            property_path,
            message,
        };
        let field = v
            .property_path
            .split('.')
            .next()
            .unwrap_or_default()
            .to_owned();
        if !field.is_empty() {
            if let Some(names) = field_names
                && !names.contains(&field)
            {
                continue;
            }
            let allowed = {
                let ctx = env.ctx();
                rupal_entity::access::field_access(
                    &ctx,
                    t,
                    "edit",
                    &field,
                    &env.account,
                    Some(entity),
                )
                .await
                .map_err(ierr)?
                .is_allowed()
            };
            if !allowed {
                continue;
            }
        }
        out.push((field, v.property_path, v.message));
    }
    Ok(out)
}

/// A violation of [`violations()`].
struct Violation {
    property_path: String,
    message: String,
}

/// `PlainTextOutput::renderFromHtml()` (pub for REST's messages).
#[must_use]
pub fn plain(html: &str) -> String {
    plain_text(html)
}

/// `EntityValidationTrait::validate()`: the 422 of the violations of the
/// fields the user may edit (`filterByFieldAccess()`), limited to
/// `field_names` when given (`filterByFields()`), one error object per
/// violation (`UnprocessableHttpEntityExceptionNormalizer`: entity-level
/// violations first, then by field in order of appearance).
pub(crate) async fn validate(
    env: &Env<'_>,
    req: &ApiRequest,
    rt: &ResourceType,
    t: &'static EntityTypeDefinition,
    storage: &SqlContentEntityStorage<'_>,
    entity: &ContentEntity,
    field_names: Option<&[String]>,
) -> Result<(), JsonApiError> {
    let mut entity_level = Vec::new();
    let mut by_field: Vec<(String, Vec<(String, String)>)> = Vec::new();
    for (field, path, message) in violations(env, req, t, storage, entity, field_names).await? {
        if field.is_empty() {
            entity_level.push((
                format!("Entity is not valid: {message}"),
                "/data".to_owned(),
            ));
            continue;
        }
        let mut pointer = format!("/data/attributes/{}", path.replace('.', "/"));
        if rt.field(&field).is_none_or(|f| f.has_one) {
            pointer = pointer.replacen(
                &format!("/data/attributes/{field}/0/"),
                &format!("/data/attributes/{field}/"),
                1,
            );
        }
        let detail = format!("{path}: {}", plain_text(&message));
        match by_field.iter_mut().find(|(f, _)| *f == field) {
            Some((_, list)) => list.push((detail, pointer)),
            None => by_field.push((field, vec![(detail, pointer)])),
        }
    }
    let violations: Vec<(String, String)> = entity_level
        .into_iter()
        .chain(by_field.into_iter().flat_map(|(_, l)| l))
        .collect();
    if violations.is_empty() {
        return Ok(());
    }
    let mut e = unprocessable("");
    e.extra.violations = violations;
    Err(e)
}

/// `PathItem::postSave()` of a new entity with an alias.
async fn save_alias(
    req: &ApiRequest,
    t: &EntityTypeDefinition,
    id: i64,
    alias: &str,
) -> Result<(), JsonApiError> {
    let alias = alias.trim().trim_end_matches('/');
    if alias.is_empty() {
        return Ok(());
    }
    let source = match t.id {
        "node" => format!("/node/{id}"),
        "taxonomy_term" => format!("/taxonomy/term/{id}"),
        other => format!("/{other}/{id}"),
    };
    let Some(pt) = rupal_entity::entity_type::entity_type("path_alias") else {
        return Ok(());
    };
    let storage = SqlContentEntityStorage::new(&req.request.services.conn, pt)
        .await
        .map_err(ierr)?;
    let ctx = save_context(req);
    let mut e = storage
        .create(
            &[
                ("path".into(), Value::str(&source)),
                ("alias".into(), Value::str(alias)),
                ("langcode".into(), Value::str("en")),
            ],
            &ctx,
        )
        .await
        .map_err(ierr)?;
    storage.save(&mut e, &ctx).await.map_err(ierr)?;
    Ok(())
}

/// The document of one resource object (`buildWrappedResponse()`).
async fn object_response(
    env: &mut Env<'_>,
    req: &ApiRequest,
    rt: &ResourceType,
    entity: &ContentEntity,
    status: u16,
    path_langcode: Option<&Value>,
) -> Result<ApiResponse, JsonApiError> {
    let mut v = env
        .normalize_content(rt, entity, &std::collections::BTreeMap::new())
        .await
        .map_err(ierr)?;
    if !entity.is_default_revision() {
        v = crate::revisions::with_latest_version_link(v);
    }
    // PHP normalizes the entity in memory: a submitted `path` item keeps its
    // `langcode` (NULL when the client sent none); a reload has the alias's.
    if let Some(langcode) = path_langcode
        && let Value::Array(o) = &mut v
        && let Some(Value::Array(attributes)) = o.get_mut("attributes")
        && let Some(Value::Array(path)) = attributes.get_mut("path")
    {
        path.insert("langcode", langcode.clone());
    }
    let location = v
        .get("links")
        .and_then(|l| l.get("self"))
        .and_then(|s| s.get("href"))
        .and_then(Value::as_str)
        .map(str::to_owned);
    let mut doc = PhpArray::new();
    doc.insert("jsonapi", document::jsonapi_member());
    doc.insert("data", v);
    let mut links = PhpArray::new();
    links.insert(
        "self",
        href(&document::request_uri(
            &req.scheme_and_http_host,
            &req.path,
            &req.raw_query,
        )),
    );
    doc.insert("links", Value::Array(links));
    let mut r = json_response(status, &Value::Array(doc), CacheableMetadata::new());
    if status == 201
        && let Some(l) = location
    {
        r.headers.push(("location".to_owned(), l));
    }
    Ok(r)
}

/// `createIndividual()`.
async fn create(
    env: &mut Env<'_>,
    req: &ApiRequest,
    rt: &ResourceType,
    t: &'static EntityTypeDefinition,
) -> Result<ApiResponse, JsonApiError> {
    let doc = decode_body(req, None)?;
    let parsed = parse_document(env, rt, t, &doc).await?;
    let conn = &req.request.services.conn;
    let storage = SqlContentEntityStorage::new(conn, t).await.map_err(ierr)?;
    let mut entity = create_entity(req, &storage, rt, t, &parsed).await?;
    // Field edit access of the submitted fields, in the resource type's
    // field order per member.
    for member in ["attributes", "relationships"] {
        for f in &rt.fields {
            let Some((_, internal, public)) = parsed
                .submitted
                .iter()
                .find(|(m, i, _)| *m == member && *i == f.internal)
            else {
                continue;
            };
            let access = {
                let ctx = env.ctx();
                rupal_entity::access::field_access(
                    &ctx,
                    t,
                    "edit",
                    internal,
                    &env.account,
                    Some(&entity),
                )
                .await
                .map_err(ierr)?
            };
            if !access.is_allowed() {
                let mut detail = format!(
                    "The current user is not allowed to POST the selected field ({public})."
                );
                if let Some(r) = access.reason().filter(|r| !r.is_empty()) {
                    detail.push(' ');
                    detail.push_str(r);
                }
                let mut e = JsonApiError::new(403, detail);
                e.pointer = Some(format!("/data/{member}/{public}"));
                return Err(e);
            }
        }
    }
    validate(env, req, rt, t, &storage, &entity, None).await?;
    // entityExists(): 409.
    if let Some(id) = &parsed.id
        && !ids_by_uuid(env, t.id, std::slice::from_ref(id))
            .await?
            .is_empty()
    {
        return Err(JsonApiError::new(409, "Conflict: Entity already exists."));
    }
    let id = storage
        .save(&mut entity, &save_context(req))
        .await
        .map_err(ierr)?;
    if let Some(alias) = &parsed.alias {
        save_alias(req, t, id, alias).await?;
    }
    let entity = reload(&storage, id).await?;
    object_response(env, req, rt, &entity, 201, parsed.path_langcode.as_ref()).await
}

async fn reload(
    storage: &SqlContentEntityStorage<'_>,
    id: i64,
) -> Result<ContentEntity, JsonApiError> {
    storage
        .load_entity(id)
        .await
        .map_err(ierr)?
        .ok_or_else(|| ierr("the saved entity vanished"))
}

/// `FieldItemList::equals()` on the stored values: items compared by
/// their non-empty property values as text.
fn items_equal(a: &[Item], b: &[Item]) -> bool {
    let norm = |items: &[Item]| -> Vec<Vec<(String, String)>> {
        items
            .iter()
            .map(|i| {
                let mut v: Vec<(String, String)> = i
                    .iter()
                    .filter(|(_, v)| !matches!(v, DbValue::Null))
                    .map(|(k, v)| (k.clone(), v.to_php_string().unwrap_or_default()))
                    .collect();
                v.sort();
                v
            })
            .collect()
    };
    norm(a) == norm(b)
}

/// `node.type.<bundle>:new_revision` (`RevisionableEntityBundleInterface`).
async fn bundle_new_revision(
    req: &ApiRequest,
    t: &EntityTypeDefinition,
    bundle: &str,
) -> Result<Option<bool>, JsonApiError> {
    let prefix = match t.id {
        "node" => "node.type",
        "block_content" => "block_content.type",
        "media" => "media.type",
        _ => return Ok(None),
    };
    let storage = rupal_config::DatabaseStorage::cached(&req.request.services.conn);
    let data = storage
        .read("", &format!("{prefix}.{bundle}"))
        .await
        .map_err(ierr)?;
    Ok(data
        .as_ref()
        .and_then(|d| d.get("new_revision"))
        .map(|v| matches!(v, Value::Bool(true) | Value::Int(1))))
}

/// `patchIndividual()`.
async fn patch(
    env: &mut Env<'_>,
    req: &ApiRequest,
    rt: &ResourceType,
    t: &'static EntityTypeDefinition,
    mut entity: ContentEntity,
) -> Result<ApiResponse, JsonApiError> {
    let conn = &req.request.services.conn;
    let storage = SqlContentEntityStorage::new(conn, t).await.map_err(ierr)?;
    // `!($entity->isLatestRevision() && $entity->isDefaultRevision())`: a
    // pending revision (content moderation) after the loaded default one.
    if t.revisionable
        && let (Some(id), Some(vid)) = (entity.id(), entity.revision_id())
        && latest_revision_id(conn, t, id)
            .await?
            .is_some_and(|latest| latest > vid)
    {
        return Err(bad(
            "Updating a resource object that has a working copy is not yet supported. See https://www.drupal.org/project/drupal/issues/2795279.",
        ));
    }
    let doc = decode_body(req, None)?;
    let parsed = parse_document(env, rt, t, &doc).await?;
    let origin = create_entity(req, &storage, rt, t, &parsed).await?;
    let uuid = entity
        .get_value("uuid", "value")
        .and_then(DbValue::to_php_string)
        .unwrap_or_default();
    let given = doc
        .get("data")
        .and_then(|d| d.get("id"))
        .map(|v| str_of(Some(v)))
        .unwrap_or_default();
    if given != uuid {
        return Err(bad(format!(
            "The selected entity ({uuid}) does not match the ID in the payload ({given})."
        )));
    }
    let field_names: Vec<String> = parsed.submitted.iter().map(|(_, i, _)| i.clone()).collect();
    let individual = format!("{}/jsonapi/{}/{uuid}", env.base, rt.path);
    for name in &field_names {
        // updateEntityField() + checkPatchFieldAccess().
        let (edit, view) = {
            let ctx = env.ctx();
            let edit = rupal_entity::access::field_access(
                &ctx,
                t,
                "edit",
                name,
                &env.account,
                Some(&entity),
            )
            .await
            .map_err(ierr)?;
            let view = rupal_entity::access::field_access(
                &ctx,
                t,
                "view",
                name,
                &env.account,
                Some(&entity),
            )
            .await
            .map_err(ierr)?;
            (edit, view)
        };
        // content_moderation's computed field: no stored items, its
        // `setValue()` sets the published status.
        if name == rupal_entity::save::MODERATION_STATE {
            if edit.is_allowed() {
                set_moderation_state(conn, &mut entity, origin.moderation_state()).await?;
            }
            continue;
        }
        let received = origin.get(name).to_vec();
        if edit.is_allowed() {
            // ContentEntityBase::onChange(): the default translation flag
            // cannot change (a LogicException: 500).
            if Some(name.as_str()) == t.key("default_langcode")
                && !items_equal(entity.get(name), &received)
            {
                return Err(JsonApiError::new(
                    500,
                    "The default translation flag cannot be changed (x-default).",
                ));
            }
            // The bundle of a saved entity does not change (PHP keeps the
            // stored bundle and saves the rest).
            if Some(name.as_str()) != t.key("bundle") {
                entity.set(name, received);
            }
            continue;
        }
        if view.is_allowed() && items_equal(entity.get(name), &received) {
            continue;
        }
        let mut detail =
            format!("The current user is not allowed to PATCH the selected field ({name}).");
        if let Some(r) = edit.reason().filter(|r| !r.is_empty()) {
            detail.push(' ');
            detail.push_str(r);
        }
        let mut e = JsonApiError::new(403, detail);
        e.pointer = Some(format!("/data/attributes/{name}"));
        e.extra.via = Some(individual);
        return Err(e);
    }
    validate(env, req, rt, t, &storage, &entity, Some(&field_names)).await?;
    if t.revisionable {
        if let Some(new_revision) = bundle_new_revision(req, t, &entity.bundle()).await? {
            entity.set_new_revision(new_revision);
        }
        if entity.is_new_revision() {
            let now = req.request.services.time.request_time();
            for (key, value) in [
                ("revision_user", DbValue::Int(uid(req))),
                ("revision_created", DbValue::Int(now)),
            ] {
                if let Some(field) = t.revision_metadata_key(key) {
                    let property = if key == "revision_user" {
                        "target_id"
                    } else {
                        "value"
                    };
                    entity.set(field, vec![vec![(property.to_owned(), value)]]);
                }
            }
        }
    }
    let id = storage
        .save(&mut entity, &save_context(req))
        .await
        .map_err(ierr)?;
    if let Some(alias) = &parsed.alias {
        save_alias(req, t, id, alias).await?;
    }
    let entity = reload_saved(&storage, id, &entity).await?;
    object_response(env, req, rt, &entity, 200, parsed.path_langcode.as_ref()).await
}

/// The highest revision ID of an entity (`getLatestRevisionId()`).
///
/// # Errors
///
/// A database error.
pub async fn latest_revision_id(
    conn: &rupal_database::Connection,
    t: &EntityTypeDefinition,
    id: i64,
) -> Result<Option<i64>, JsonApiError> {
    let (Some(table), Some(rev_key), Some(id_key)) =
        (t.revision_table, t.key("revision"), t.key("id"))
    else {
        return Ok(None);
    };
    Ok(conn
        .fetch_field(
            &format!("SELECT MAX([{rev_key}]) FROM {{{table}}} WHERE [{id_key}] = :id"),
            &rupal_database::args![":id" => id],
        )
        .await
        .map_err(ierr)?
        .as_ref()
        .and_then(|v| v.as_i64().or_else(|| v.to_php_string()?.parse().ok())))
}

/// `$destination->set('moderation_state', ...)` of a submitted state
/// (`None`: not submitted, nothing changes).
async fn set_moderation_state(
    conn: &rupal_database::Connection,
    entity: &mut ContentEntity,
    state: Option<&str>,
) -> Result<(), JsonApiError> {
    let Some(state) = state else {
        return Ok(());
    };
    match rupal_entity::access::moderation_workflow(conn, entity.entity_type().id, &entity.bundle())
        .await
        .map_err(ierr)?
    {
        Some(workflow) => rupal_entity::moderation::set_state(entity, &workflow, state),
        None => entity.set_moderation_state(Some(state.to_owned())),
    }
    Ok(())
}

/// The saved entity as PHP normalizes it after `save()`: the default
/// revision reloaded, a pending (non-default) revision by its revision ID.
///
/// # Errors
///
/// A database error, or the entity is gone.
pub async fn reload_saved(
    storage: &SqlContentEntityStorage<'_>,
    id: i64,
    saved: &ContentEntity,
) -> Result<ContentEntity, JsonApiError> {
    if !saved.is_default_revision()
        && let Some(vid) = saved.revision_id()
        && let Some(revision) = storage.load_revision_entity(vid).await.map_err(ierr)?
    {
        return Ok(revision);
    }
    reload(storage, id).await
}

/// `deleteIndividual()`.
async fn delete(
    req: &ApiRequest,
    t: &EntityTypeDefinition,
    entity: &ContentEntity,
) -> Result<ApiResponse, JsonApiError> {
    let id = entity.id().ok_or_else(|| ierr("no ID"))?;
    match t.id {
        "node" => rupal_module_node::form::delete_node(&req.request.services, id)
            .await
            .map_err(ierr)?,
        // AccountCancellation::cancel() with `user.settings:cancel_method`
        // and the non-progressive batch.
        "user" => crate::user_cancel::cancel(req, u64::try_from(id).unwrap_or(0)).await?,
        other => rupal_entity_form::delete_entity(&req.request.services.conn, other, id)
            .await
            .map_err(ierr)?,
    }
    Ok(no_content())
}

fn no_content() -> ApiResponse {
    ApiResponse {
        status: 204,
        headers: Vec::new(),
        body: String::new(),
        cacheability: CacheableMetadata::new(),
        routing_exception: false,
        cacheable_response: true,
    }
}

/// A `ResourceIdentifier` (type, id, meta).
#[derive(Debug, Clone)]
struct Identifier {
    type_name: String,
    id: String,
    meta: serde_json::Map<String, Json>,
}

impl Identifier {
    /// `ResourceIdentifier::compare()` without arity.
    fn key(&self) -> String {
        format!("{}:{}", self.type_name, self.id)
    }
}

/// `ResourceIdentifierNormalizer::denormalize()` of a relationship body.
fn parse_identifiers(
    env: &Env<'_>,
    field: &Field,
    doc: &Json,
) -> Result<Vec<Identifier>, JsonApiError> {
    let invalid = || bad("Invalid body payload for the relationship.");
    let data = doc.get("data").cloned().unwrap_or(Json::Null);
    let list: Vec<Json> = if field.has_one {
        if data.is_null() {
            Vec::new()
        } else if json_empty(data.get("type")) || json_empty(data.get("id")) {
            return Err(invalid());
        } else {
            vec![data]
        }
    } else {
        let Json::Array(a) = data else {
            return Err(invalid());
        };
        if a.iter()
            .any(|e| json_empty(e.get("type")) || json_empty(e.get("id")))
        {
            return Err(invalid());
        }
        a
    };
    let target = field.target_type.clone().unwrap_or_default();
    let targets: Vec<String> = env
        .repo
        .types
        .iter()
        .filter(|t| t.entity_type_id == target)
        .map(|t| t.type_name.clone())
        .collect();
    let mut out: Vec<Identifier> = Vec::new();
    for v in list {
        let type_name = str_of(v.get("type"));
        if !targets.contains(&type_name) {
            return Err(bad(format!(
                "The provided type ({type_name}) does not match the destination resource types ({}).",
                targets.join(", ")
            )));
        }
        let id = Identifier {
            type_name,
            id: str_of(v.get("id")),
            meta: v
                .get("meta")
                .and_then(Json::as_object)
                .cloned()
                .unwrap_or_default(),
        };
        if out.iter().any(|o| o.key() == id.key()) {
            return Err(bad(
                "Duplicate relationships are not permitted. Use `meta.arity` to distinguish resource identifiers with matching `type` and `id` values.",
            ));
        }
        out.push(id);
    }
    Ok(out)
}

/// `ResourceIdentifier::toResourceIdentifiersWithArityRequired()` of the
/// entity's field (type and UUID of each target).
async fn current_identifiers(
    env: &Env<'_>,
    rt: &ResourceType,
    field: &Field,
    entity: &ContentEntity,
) -> Result<Vec<Identifier>, JsonApiError> {
    let targets = env
        .targets(rt, field, &Entity::Content(Box::new(entity.clone())))
        .await
        .map_err(ierr)?;
    let mut out = Vec::new();
    for (target_type, target) in targets {
        let Some(trt) = env.target_resource_type(&target_type, &target) else {
            continue;
        };
        let Entity::Content(c) = &target else {
            continue;
        };
        out.push(Identifier {
            type_name: trt.type_name.clone(),
            id: c
                .get_value("uuid", "value")
                .and_then(DbValue::to_php_string)
                .unwrap_or_default(),
            meta: serde_json::Map::new(),
        });
    }
    Ok(out)
}

/// `getEntityFromResourceIdentifier()` + the item values (`target_id` and
/// the meta without `arity`).
async fn identifier_item(env: &Env<'_>, id: &Identifier) -> Result<Item, JsonApiError> {
    let Some(rt) = env.repo.get(&id.type_name) else {
        return Err(bad(format!(
            "The resource type `{}` does not exist.",
            id.type_name
        )));
    };
    let found = target_ids_by_uuid(env, &rt.entity_type_id, std::slice::from_ref(&id.id)).await?;
    let Some((_, target_id)) = found.first() else {
        return Err(bad(format!(
            "The targeted `{}` resource with ID `{}` does not exist.",
            id.type_name, id.id
        )));
    };
    let mut item: Item = vec![(
        "target_id".to_owned(),
        rupal_entity::save::db_value(target_id),
    )];
    for (k, v) in &id.meta {
        if k == "arity" {
            continue;
        }
        item.push((k.clone(), rupal_entity::save::db_value(&json_to_php(v))));
    }
    Ok(item)
}

/// `relationshipResponseRequiresBody()`: the final identifiers contain one
/// the client did not send.
fn requires_body(received: &[Identifier], final_ids: &[Identifier]) -> bool {
    final_ids
        .iter()
        .any(|f| !received.iter().any(|r| r.key() == f.key()))
}

/// The relationship write controllers.
async fn relationship(
    env: &mut Env<'_>,
    req: &ApiRequest,
    op: WriteOp,
    rt: &ResourceType,
    t: &'static EntityTypeDefinition,
    mut entity: ContentEntity,
    field: &Field,
) -> Result<ApiResponse, JsonApiError> {
    let doc = decode_body(req, Some(&field.public))?;
    let received = parse_identifiers(env, field, &doc)?;
    let conn = &req.request.services.conn;
    let storage = SqlContentEntityStorage::new(conn, t).await.map_err(ierr)?;
    let original = current_identifiers(env, rt, field, &entity).await?;
    let status = match op {
        WriteOp::RelationshipAdd => {
            if field.has_one {
                return Err(JsonApiError::new(
                    409,
                    format!(
                        "You can only POST to to-many relationships. {} is a to-one relationship.",
                        field.public
                    ),
                ));
            }
            let new: Vec<&Identifier> = received
                .iter()
                .filter(|r| !original.iter().any(|o| o.key() == r.key()))
                .collect();
            if new.is_empty() {
                if requires_body(&received, &original) {
                    200
                } else {
                    204
                }
            } else {
                let mut items = entity.get(&field.internal).to_vec();
                for id in new {
                    items.push(identifier_item(env, id).await?);
                }
                entity.set(&field.internal, items);
                validate(env, req, rt, t, &storage, &entity, None).await?;
                storage
                    .save(&mut entity, &save_context(req))
                    .await
                    .map_err(ierr)?;
                let final_ids = current_identifiers(env, rt, field, &entity).await?;
                if requires_body(&received, &final_ids) {
                    200
                } else {
                    204
                }
            }
        }
        WriteOp::RelationshipReplace => {
            if field.has_one && received.len() > 1 {
                return Err(bad(format!(
                    "Provide a single relationship so to-one relationship fields ({}).",
                    field.internal
                )));
            }
            let mut items = Vec::new();
            for id in &received {
                items.push(identifier_item(env, id).await?);
            }
            entity.set(&field.internal, items);
            validate(env, req, rt, t, &storage, &entity, None).await?;
            storage
                .save(&mut entity, &save_context(req))
                .await
                .map_err(ierr)?;
            let final_ids = current_identifiers(env, rt, field, &entity).await?;
            if requires_body(&received, &final_ids) {
                200
            } else {
                204
            }
        }
        _ => {
            if field.has_one {
                return Err(JsonApiError::new(
                    409,
                    format!(
                        "You can only DELETE from to-many relationships. {} is a to-one relationship.",
                        field.public
                    ),
                ));
            }
            let items: Vec<Item> = entity
                .get(&field.internal)
                .iter()
                .zip(original.iter())
                .filter(|(_, o)| !received.iter().any(|r| r.key() == o.key()))
                .map(|(i, _)| i.clone())
                .collect();
            entity.set(&field.internal, items);
            validate(env, req, rt, t, &storage, &entity, None).await?;
            storage
                .save(&mut entity, &save_context(req))
                .await
                .map_err(ierr)?;
            204
        }
    };
    if status == 204 {
        return Ok(no_content());
    }
    // getRelationship() with the status.
    let id = entity.id().ok_or_else(|| ierr("no ID"))?;
    let entity = reload(&storage, id).await?;
    let mut only = std::collections::BTreeMap::new();
    only.insert(rt.type_name.clone(), vec![field.public.clone()]);
    let normalized = env
        .normalize_content(rt, &entity, &only)
        .await
        .map_err(ierr)?;
    let rel = normalized
        .get("relationships")
        .and_then(|r| r.get(field.public.as_str()))
        .cloned()
        .unwrap_or(Value::Null);
    let mut doc = PhpArray::new();
    doc.insert("jsonapi", document::jsonapi_member());
    doc.insert("data", rel.get("data").cloned().unwrap_or(Value::Null));
    let mut links = PhpArray::new();
    links.insert(
        "related",
        rel.get("links")
            .and_then(|l| l.get("related"))
            .cloned()
            .unwrap_or(Value::Null),
    );
    links.insert(
        "self",
        href(&document::request_uri(
            &req.scheme_and_http_host,
            &req.path,
            &req.raw_query,
        )),
    );
    doc.insert("links", Value::Array(links));
    Ok(json_response(
        status,
        &Value::Array(doc),
        CacheableMetadata::new(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc3339_dates_are_unix_timestamps() {
        // PHP: (new DateTime('2025-06-01T10:00:00+00:00'))->getTimestamp().
        assert_eq!(rfc3339("2025-06-01T10:00:00+00:00"), Some(1_748_772_000));
        assert_eq!(rfc3339("2026-01-01T00:00:00Z"), Some(1_767_225_600));
        assert_eq!(
            rfc3339("2026-01-01T01:00:00.123+01:00"),
            Some(1_767_225_600)
        );
        assert_eq!(rfc3339("1969-12-31T23:59:59+00:00"), Some(-1));
        assert_eq!(rfc3339("2026-01-01 00:00:00"), None);
        assert_eq!(rfc3339("2026-13-01T00:00:00Z"), None);
    }

    #[test]
    fn client_ids_must_be_uuids() {
        assert!(uuid_is_valid("02000000-0000-4000-8000-000000000001"));
        assert!(uuid_is_valid("2E69E993-8975-4019-8363-F0FEF51688A2"));
        assert!(!uuid_is_valid("not-a-uuid"));
        assert!(!uuid_is_valid("02000000-0000-4000-8000-00000000000g"));
        assert!(!uuid_is_valid("020000000000-4000-8000-0000-00000000"));
    }

    #[test]
    fn relationship_response_needs_a_body_only_for_unsent_identifiers() {
        let id = |t: &str, i: &str| Identifier {
            type_name: t.into(),
            id: i.into(),
            meta: serde_json::Map::new(),
        };
        let sent = [id("taxonomy_term--tags", "a")];
        assert!(!requires_body(&sent, &[id("taxonomy_term--tags", "a")]));
        assert!(requires_body(
            &sent,
            &[
                id("taxonomy_term--tags", "a"),
                id("taxonomy_term--tags", "b")
            ]
        ));
    }

    #[test]
    fn equal_items_ignore_null_properties_and_types() {
        let a: Vec<Item> = vec![vec![("value".into(), DbValue::Int(1))]];
        let b: Vec<Item> = vec![vec![
            ("value".into(), DbValue::Str("1".into())),
            ("x".into(), DbValue::Null),
        ]];
        assert!(items_equal(&a, &b));
        assert!(!items_equal(&a, &[]));
    }
}
