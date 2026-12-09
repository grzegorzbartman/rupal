//! `RequestHandler::handle()` and `EntityResource` (`get()`, `post()`,
//! `patch()`, `delete()`) for content entities in the `json` and `xml` formats
//! (the response in `_format`, the body in
//! its `Content-Type` format; `PUT` has no route, the router answers 405).

use rupal_access::AccessResult;
use rupal_cache::CacheableMetadata;
use rupal_entity::entity_type::EntityTypeDefinition;
use rupal_entity::save::{ContentEntity, SaveContext};
use rupal_entity::sql::{Item, SqlContentEntityStorage};
use rupal_module_jsonapi::resource::Env;
use rupal_module_jsonapi::resource_type::ResourceType;
use rupal_page::api::{ApiRequest, ApiResponse};
use rupal_php_compat::{PhpArray, Value};
use rupal_session::AccountInterface;
use serde_json::Value as Json;

use crate::normalize;

/// An HTTP exception of the resource (`{"message": ...}`).
#[derive(Debug, Clone)]
struct RestError {
    status: u16,
    message: String,
    headers: Vec<(String, String)>,
    /// Thrown while routing (parameter conversion, route access): the
    /// dynamic page cache says `UNCACHEABLE (<status>)` for a GET.
    routing: bool,
    /// An exception that is no HTTP exception: `FinalExceptionSubscriber`'s
    /// plain 500 in every format (`error_level: hide`).
    fatal: bool,
}

impl RestError {
    fn new(status: u16, message: impl Into<String>) -> Self {
        Self {
            status,
            message: message.into(),
            headers: Vec::new(),
            routing: false,
            fatal: false,
        }
    }

    fn fatal(message: impl Into<String>) -> Self {
        Self {
            fatal: true,
            ..Self::new(500, message)
        }
    }

    fn routing(status: u16, message: impl Into<String>) -> Self {
        Self {
            routing: true,
            ..Self::new(status, message)
        }
    }
}

fn ierr(e: impl std::fmt::Display) -> RestError {
    RestError::new(500, e.to_string())
}

/// A `rest` channel notice (`$this->logger->notice()` of `EntityResource`).
async fn log_notice(req: &ApiRequest, message: &str, placeholders: &[(&str, String)]) {
    let services = &req.request.services;
    let db = rupal_logger::DbLog::new(std::sync::Arc::clone(&services.conn));
    let vars: Vec<(String, rupal_logger::LogValue)> = placeholders
        .iter()
        .map(|(k, v)| ((*k).to_owned(), rupal_logger::LogValue::Str(v.clone())))
        .collect();
    let meta = rupal_logger::LogMeta {
        channel: "rest".into(),
        link: String::new(),
        uid: i64::try_from(req.account.id()).unwrap_or(0),
        request_uri: format!("{}{}", req.scheme_and_http_host, req.request.request_uri),
        referer: req.request.header("referer").unwrap_or_default().to_owned(),
        ip: req.request.client_ip.clone(),
        timestamp: services.time.request_time(),
    };
    let _ = db
        .log(rupal_logger::RfcLogLevel::Notice, message, &vars, &meta)
        .await;
}

/// A serialization format of the REST routes (`_format`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// `json` (`application/json`).
    Json,
    /// `xml` (`text/xml; charset=utf-8`, Symfony's `XmlEncoder`).
    Xml,
}

impl Format {
    /// The format of a `_format` or `Content-Type` format name.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "json" => Some(Self::Json),
            "xml" => Some(Self::Xml),
            _ => None,
        }
    }
}

/// `$request->getRequestFormat()`: the `_format` query parameter (the
/// routes require it); `json` otherwise.
fn request_format(req: &ApiRequest) -> Format {
    req.request
        .query
        .get("_format")
        .and_then(Value::as_str)
        .and_then(Format::from_name)
        .unwrap_or(Format::Json)
}

/// A `ResourceResponse` serialized in `format` (`ResourceResponseSubscriber`).
fn response(
    format: Format,
    status: u16,
    body: &Value,
    cacheability: CacheableMetadata,
) -> ApiResponse {
    let (content_type, body) = match format {
        Format::Json => ("application/json", rupal_page::json::encode(body)),
        Format::Xml => match rupal_module_serialization::xml::encode(body) {
            Ok(xml) => (rupal_module_serialization::xml::CONTENT_TYPE, xml),
            // A value libxml2 cannot write: the exception's 500.
            Err(e) => {
                let mut b = PhpArray::new();
                b.insert("message", Value::str(&e.0));
                let xml =
                    rupal_module_serialization::xml::encode(&Value::Array(b)).unwrap_or_default();
                return ApiResponse {
                    status: 500,
                    headers: vec![(
                        "content-type".to_owned(),
                        rupal_module_serialization::xml::CONTENT_TYPE.to_owned(),
                    )],
                    body: xml,
                    cacheability: CacheableMetadata {
                        max_age: rupal_cache::MaxAge::UNCACHEABLE,
                        ..CacheableMetadata::new()
                    },
                    routing_exception: false,
                    cacheable_response: true,
                };
            }
        },
    };
    ApiResponse {
        status,
        headers: vec![("content-type".to_owned(), content_type.to_owned())],
        body,
        cacheability,
        routing_exception: false,
        cacheable_response: true,
    }
}

/// `ExceptionJsonSubscriber` / serialization's `DefaultExceptionSubscriber`:
/// `{"message": ...}` in the request format.
fn error_response(format: Format, e: &RestError) -> ApiResponse {
    if e.fatal {
        return ApiResponse {
            status: 500,
            headers: vec![(
                "content-type".to_owned(),
                "text/plain; charset=utf-8".to_owned(),
            )],
            body: "The website encountered an unexpected error. Try again later.".to_owned(),
            cacheability: CacheableMetadata {
                max_age: rupal_cache::MaxAge::UNCACHEABLE,
                ..CacheableMetadata::new()
            },
            routing_exception: false,
            cacheable_response: true,
        };
    }
    let mut body = PhpArray::new();
    body.insert("message", Value::str(&e.message));
    let mut r = response(
        format,
        e.status,
        &Value::Array(body),
        CacheableMetadata {
            max_age: rupal_cache::MaxAge::UNCACHEABLE,
            ..CacheableMetadata::new()
        },
    );
    r.headers.extend(e.headers.iter().cloned());
    r.routing_exception = e.routing;
    // CacheableAccessDeniedHttpException, basic_auth's
    // CacheableUnauthorizedHttpException: a `CacheableResponse`; the other
    // exceptions (the parameter converter's 404, 405, 415, 400, 422) give
    // a plain `Response`.
    r.cacheable_response = matches!(e.status, 401 | 403);
    r
}

/// Handles one request of a REST route.
pub async fn handle(req: &ApiRequest) -> ApiResponse {
    let format = request_format(req);
    if let Some(e) = &req.exception {
        let mut err = RestError::routing(e.status, &e.message);
        err.headers.extend(e.headers.iter().cloned());
        return error_response(format, &err);
    }
    match run(req, format).await {
        Ok(r) => r,
        Err(e) => error_response(format, &e),
    }
}

fn uid(req: &ApiRequest) -> i64 {
    i64::try_from(req.account.id()).unwrap_or(0)
}

fn save_context(req: &ApiRequest) -> SaveContext<'_> {
    SaveContext {
        time: req.request.services.time.as_ref(),
        current_user: uid(req),
        default_langcode: "en",
    }
}

/// The 403 of a route access check, or basic_auth's 401 challenge.
async fn route_denied(req: &ApiRequest, access: &AccessResult) -> RestError {
    match rupal_page::auth::challenge(&req.request.services.conn, &req.request.headers, &req.route)
        .await
    {
        Ok(Some(h)) => {
            let mut e = RestError::routing(401, "No authentication credentials provided.");
            e.headers.push(("www-authenticate".to_owned(), h));
            e
        }
        Ok(None) => RestError::routing(403, access.reason().unwrap_or_default()),
        Err(e) => ierr(e),
    }
}

/// The ID of the route's `rest.resource.*` config.
fn resource_config_id(req: &ApiRequest) -> String {
    req.route
        .default("_rest_resource_config")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

/// The resource config's entity type (`entity:<type>`).
async fn resource_entity_type(
    req: &ApiRequest,
) -> Result<&'static EntityTypeDefinition, RestError> {
    let id = resource_config_id(req);
    let storage = rupal_config::DatabaseStorage::cached(&req.request.services.conn);
    let config = storage
        .read("", &format!("rest.resource.{id}"))
        .await
        .map_err(ierr)?;
    let plugin = config
        .as_ref()
        .and_then(|c| c.get("plugin_id"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    plugin
        .strip_prefix("entity:")
        .and_then(rupal_entity::entity_type::entity_type)
        .ok_or_else(|| RestError::new(501, format!("not implemented: REST resource {plugin}")))
}

fn bundle_type(env: &Env<'_>, t: &EntityTypeDefinition, bundle: &str) -> Option<ResourceType> {
    env.repo.get_by(t.id, bundle).cloned()
}

async fn rest_normalize(
    env: &mut Env<'_>,
    t: &EntityTypeDefinition,
    e: &ContentEntity,
) -> Result<Value, RestError> {
    let rt = bundle_type(env, t, &e.bundle()).ok_or_else(|| ierr("no bundle"))?;
    normalize::normalize(env, &rt, e).await.map_err(ierr)
}

async fn run(req: &ApiRequest, format: Format) -> Result<ApiResponse, RestError> {
    let t = resource_entity_type(req).await?;
    let mut env = rupal_module_jsonapi::controller::env(req)
        .await
        .map_err(ierr)?;
    let method = req.request.method.as_str();
    // The `{<entity type>}` parameter converter (a routing exception: 404).
    let entity = if method == "POST" {
        None
    } else {
        let raw = req
            .request
            .raw_parameters
            .get(t.id)
            .and_then(rupal_typed_data::php::to_string)
            .unwrap_or_default();
        let loaded = match raw.parse::<i64>() {
            Ok(id) => env.load_content(t.id, id).await.map_err(ierr)?,
            Err(_) => None,
        };
        let Some(rupal_module_jsonapi::resource::Entity::Content(e)) = loaded else {
            return Err(RestError::routing(
                404,
                format!(
                    "The \"{}\" parameter was not converted for the path \"{}\" (route name: \"{}\")",
                    t.id,
                    req.route.path(),
                    req.route_name
                ),
            ));
        };
        Some(*e)
    };
    // The route requirements: `_entity_access` / `_entity_create_any_access`
    // and `_csrf_request_header_token` (GET is always allowed by the latter).
    let access = match (&entity, method) {
        (Some(e), m) => {
            let operation = match m {
                "PATCH" => "update",
                "DELETE" => "delete",
                _ => "view",
            };
            let ctx = env.ctx();
            rupal_entity::access::access(&ctx, e, operation, &env.account)
                .await
                .map_err(ierr)?
        }
        (None, _) => {
            // EntityCreateAnyAccessCheck: create access for any bundle.
            let mut result = AccessResult::neutral(None);
            let bundles: Vec<String> = env
                .repo
                .types
                .iter()
                .filter(|r| r.entity_type_id == t.id)
                .map(|r| r.bundle.clone())
                .collect();
            for b in bundles {
                result = result.or_if(&rupal_entity::access::create_access(
                    t,
                    Some(&b),
                    &env.account,
                ));
            }
            result
        }
    };
    let access = if method == "GET" {
        access
    } else {
        access.and_if(
            &rupal_module_jsonapi::write::csrf_access(req)
                .await
                .map_err(|e| RestError::new(e.status, e.detail))?,
        )
    };
    if !access.is_allowed() {
        return Err(route_denied(req, &access).await);
    }
    match (method, entity) {
        ("GET", Some(e)) => {
            let v = rest_normalize(&mut env, t, &e).await?;
            let mut cacheability = env.cacheability.clone();
            cacheability.add_tags(&[
                format!("{}:{}", t.id, e.id().unwrap_or(0)),
                format!("config:rest.resource.{}", resource_config_id(req)),
            ]);
            Ok(response(format, 200, &v, cacheability))
        }
        ("POST", None) => post(&mut env, req, t, format).await,
        ("PATCH", Some(e)) => patch(&mut env, req, t, e, format).await,
        ("DELETE", Some(e)) => {
            let id = e.id().unwrap_or(0);
            match t.id {
                "node" => rupal_module_node::form::delete_node(&req.request.services, id)
                    .await
                    .map_err(ierr)?,
                // `$entity->delete()` of a user (no cancellation): comment's and node's
                // `hook_user_predelete()` and the user's rows.
                "user" => rupal_module_jsonapi::user_cancel::cancellation(req)
                    .delete_user(u64::try_from(id).unwrap_or(0))
                    .await
                    .map_err(|e| {
                        let e = rupal_module_jsonapi::user_cancel::page_error(e);
                        RestError::new(e.status, e.detail)
                    })?,
                other => rupal_entity_form::delete_entity(&req.request.services.conn, other, id)
                    .await
                    .map_err(ierr)?,
            }
            // `$this->logger->notice('Deleted entity %type with ID %id.')`.
            log_notice(
                req,
                "Deleted entity %type with ID %id.",
                &[("%type", t.id.to_owned()), ("%id", id.to_string())],
            )
            .await;
            Ok(ApiResponse {
                status: 204,
                headers: Vec::new(),
                body: String::new(),
                cacheability: CacheableMetadata::new(),
                routing_exception: false,
                cacheable_response: true,
            })
        }
        _ => Err(RestError::new(405, "Method not allowed.")),
    }
}

/// `RequestHandler::deserialize()` + the serializer: the denormalized
/// values (`None`: no body).
async fn deserialize(
    env: &Env<'_>,
    req: &ApiRequest,
    t: &'static EntityTypeDefinition,
) -> Result<Option<(ResourceType, normalize::Denormalized)>, RestError> {
    let body = req.request.content.as_slice();
    if body.is_empty() {
        return Ok(None);
    }
    // The decoder of the request's `Content-Type` format (the route's
    // `_content_type_format` allowed it); a decoding error is a 400.
    let content_format = req
        .request
        .header("content-type")
        .and_then(rupal_routing::request_content_format)
        .and_then(Format::from_name)
        .unwrap_or(Format::Json);
    let data = match content_format {
        Format::Json => {
            let json: Json =
                serde_json::from_slice(body).map_err(|_| RestError::new(400, "Syntax error"))?;
            normalize::json_to_php(&json)
        }
        Format::Xml => {
            rupal_module_serialization::xml::decode(body).map_err(|m| RestError::new(400, m))?
        }
    };
    let (rt, d) = normalize::denormalize(env, |b| bundle_type(env, t, b), t, &data)
        .await
        .map_err(|e| match e {
            normalize::DenormalizeError::Unprocessable(m) => RestError::new(422, m),
            normalize::DenormalizeError::Fatal(m) => RestError::fatal(m),
        })?;
    Ok(Some((rt, d)))
}

/// `EntityResourceValidationTrait::validate()`.
async fn validate(
    env: &Env<'_>,
    req: &ApiRequest,
    t: &'static EntityTypeDefinition,
    storage: &SqlContentEntityStorage<'_>,
    entity: &ContentEntity,
    fields: Option<&[String]>,
) -> Result<(), RestError> {
    let list = rupal_module_jsonapi::write::violations(env, req, t, storage, entity, fields)
        .await
        .map_err(|e| RestError::new(e.status, e.detail))?;
    if list.is_empty() {
        return Ok(());
    }
    let mut message = "Unprocessable Entity: validation failed.\n".to_owned();
    for (_, path, m) in list {
        message.push_str(&format!(
            "{path}: {}\n",
            rupal_module_jsonapi::write::plain(&m)
        ));
    }
    Err(RestError::new(422, message))
}

async fn field_access(
    env: &Env<'_>,
    t: &'static EntityTypeDefinition,
    operation: &str,
    field: &str,
    entity: &ContentEntity,
) -> Result<AccessResult, RestError> {
    let ctx = env.ctx();
    rupal_entity::access::field_access(&ctx, t, operation, field, &env.account, Some(entity))
        .await
        .map_err(ierr)
}

async fn reload(
    storage: &SqlContentEntityStorage<'_>,
    id: i64,
) -> Result<ContentEntity, RestError> {
    storage
        .load_entity(id)
        .await
        .map_err(ierr)?
        .ok_or_else(|| ierr("the saved entity vanished"))
}

/// `EntityResource::post()`. A moderated bundle: the computed `moderation_state` field, the `ModerationState`
/// constraint and the denied `status` edit come from rupal-entity.
async fn post(
    env: &mut Env<'_>,
    req: &ApiRequest,
    t: &'static EntityTypeDefinition,
    format: Format,
) -> Result<ApiResponse, RestError> {
    let Some((_rt, d)) = deserialize(env, req, t).await? else {
        return Err(RestError::new(400, "No entity content received."));
    };
    let storage = SqlContentEntityStorage::new(&req.request.services.conn, t)
        .await
        .map_err(ierr)?;
    let mut entity = storage
        .create(&d.values, &save_context(req))
        .await
        .map_err(ierr)?;
    let create = rupal_entity::access::create_access(t, Some(&entity.bundle()), &env.account);
    if !create.is_allowed() {
        let fallback = if entity.bundle() == t.id {
            format!("You are not authorized to create this {} entity.", t.id)
        } else {
            format!(
                "You are not authorized to create this {} entity of type {}.",
                t.id,
                entity.bundle()
            )
        };
        return Err(RestError::new(
            403,
            create
                .reason()
                .filter(|r| !r.is_empty())
                .map_or(fallback, str::to_owned),
        ));
    }
    // checkEditFieldAccess().
    for name in &d.submitted {
        if !field_access(env, t, "edit", name, &entity)
            .await?
            .is_allowed()
        {
            return Err(RestError::new(
                403,
                format!("Access denied on creating field '{name}'."),
            ));
        }
    }
    validate(env, req, t, &storage, &entity, None).await?;
    let id = storage
        .save(&mut entity, &save_context(req))
        .await
        .map_err(ierr)?;
    let entity = reload(&storage, id).await?;
    let v = rest_normalize(env, t, &entity).await?;
    let mut r = response(format, 201, &v, CacheableMetadata::new());
    if let Some(path) = crate::routes::entity_paths(t.id).map(|(c, _)| c) {
        let path = path
            .split_once('{')
            .map_or_else(|| path.to_owned(), |(p, _)| format!("{p}{id}"));
        r.headers.push((
            "location".to_owned(),
            format!("{}{path}", req.scheme_and_http_host),
        ));
    }
    Ok(r)
}

/// `FieldItemList::equals()` on stored values (text of non-NULL properties).
fn items_equal(a: &[Item], b: &[Item]) -> bool {
    let norm = |items: &[Item]| -> Vec<Vec<(String, String)>> {
        items
            .iter()
            .map(|i| {
                let mut v: Vec<(String, String)> = i
                    .iter()
                    .filter(|(_, v)| !v.is_null())
                    .map(|(k, v)| (k.clone(), v.to_php_string().unwrap_or_default()))
                    .collect();
                v.sort();
                v
            })
            .collect()
    };
    norm(a) == norm(b)
}

/// `EntityResource::patch()`.
async fn patch(
    env: &mut Env<'_>,
    req: &ApiRequest,
    t: &'static EntityTypeDefinition,
    mut original: ContentEntity,
    format: Format,
) -> Result<ApiResponse, RestError> {
    let Some((_rt, d)) = deserialize(env, req, t).await? else {
        return Err(RestError::new(400, "No entity content received."));
    };
    let storage = SqlContentEntityStorage::new(&req.request.services.conn, t)
        .await
        .map_err(ierr)?;
    let received = storage
        .create(&d.values, &save_context(req))
        .await
        .map_err(ierr)?;
    let mut changed: Vec<String> = Vec::new();
    for name in &d.submitted {
        // content_moderation's computed field: compared with the computed state, set with its
        // published status.
        if name == rupal_entity::save::MODERATION_STATE {
            let conn = &req.request.services.conn;
            let current = rupal_entity::moderation::computed_state(conn, &original)
                .await
                .map_err(ierr)?;
            let given = received.moderation_state().unwrap_or_default();
            if current.as_deref().unwrap_or_default() == given {
                continue;
            }
            match rupal_entity::access::moderation_workflow(conn, t.id, &original.bundle())
                .await
                .map_err(ierr)?
            {
                Some(w) => rupal_entity::moderation::set_state(&mut original, &w, given),
                None => original.set_moderation_state(Some(given.to_owned())),
            }
            changed.push(name.clone());
            continue;
        }
        let new_items = received.get(name).to_vec();
        if Some(name.as_str()) == t.key("langcode") && new_items.is_empty() {
            continue;
        }
        // checkPatchFieldAccess(): an unchanged viewable field is skipped.
        if field_access(env, t, "view", name, &original)
            .await?
            .is_allowed()
            && items_equal(original.get(name), &new_items)
        {
            continue;
        }
        let edit = field_access(env, t, "edit", name, &original).await?;
        if !edit.is_allowed() {
            let mut message = format!("Access denied on updating field '{name}'.");
            if let Some(r) = edit.reason().filter(|r| !r.is_empty()) {
                message.push(' ');
                message.push_str(r);
            }
            return Err(RestError::new(403, message));
        }
        // ContentEntityBase::onChange(): a LogicException (500); the bundle of
        // a saved entity does not change (as in JSON:API's PATCH).
        if Some(name.as_str()) == t.key("default_langcode") {
            return Err(RestError::new(
                500,
                "The default translation flag cannot be changed (x-default).",
            ));
        }
        if Some(name.as_str()) == t.key("bundle") {
            continue;
        }
        changed.push(name.clone());
        original.set(name, new_items);
    }
    if !changed.is_empty() {
        validate(env, req, t, &storage, &original, Some(&changed)).await?;
        storage
            .save(&mut original, &save_context(req))
            .await
            .map_err(ierr)?;
    }
    let id = original.id().ok_or_else(|| ierr("no ID"))?;
    // A pending revision (content moderation) is the response's entity.
    let entity = rupal_module_jsonapi::write::reload_saved(&storage, id, &original)
        .await
        .map_err(|e| RestError::new(e.status, e.detail))?;
    let v = rest_normalize(env, t, &entity).await?;
    Ok(response(format, 200, &v, CacheableMetadata::new()))
}
