//! The GET controllers and the top-level document
//! (`JsonApiDocumentTopLevelNormalizer`).

use std::collections::BTreeMap;

use rupal_cache::CacheableMetadata;
use rupal_page::api::{ApiRequest, ApiResponse};
use rupal_php_compat::{PhpArray, Value};
use rupal_session::AccountInterface;

use crate::document::{self, JsonApiError, href};
use crate::query::{self, Params};
use crate::resource::{Entity, Env, Item, error_response, json_response};
use crate::resource_type::{Repository, ResourceType};

/// Which controller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    EntryPoint,
    Collection,
    Individual,
    Related,
    Relationship,
    /// `FileUpload::handleFileUploadForNewResource()` and
    /// `handleFileUploadForExistingResource()` (POST, [`crate::upload`];
    /// other methods: the route's 405).
    FileUpload,
}

pub async fn env(req: &ApiRequest) -> Result<Env<'_>, String> {
    let conn: &rupal_database::Connection = &req.request.services.conn;
    let account = rupal_access::Account::load(
        conn,
        req.account.clone(),
        rupal_access::AccessPolicyProcessor::default(),
    )
    .await
    .map_err(|e| e.to_string())?;
    let public = req
        .request
        .services
        .settings
        .public_files()
        .to_string_lossy()
        .into_owned();
    env_for(conn, account, req.scheme_and_http_host.clone(), &public).await
}

/// The [`Env`] of a request outside the API routes (the views
/// `rest_export` display): the account, the
/// `getSchemeAndHttpHost()` and the public files path of the settings.
///
/// # Errors
///
/// A database error.
pub async fn env_for<'a>(
    conn: &'a rupal_database::Connection,
    account: rupal_access::Account,
    base: String,
    public: &str,
) -> Result<Env<'a>, String> {
    let storage = rupal_config::DatabaseStorage::cached(conn);
    let mut prefixes: Vec<&str> = crate::resource_type::CONFIG_PREFIXES.to_vec();
    prefixes.push("filter.");
    prefixes.push("user.settings");
    let names = storage
        .list_all_prefixes("", &prefixes)
        .await
        .map_err(|e| e.to_string())?;
    let mut config = BTreeMap::new();
    for (name, data) in storage
        .read_multiple("", &names)
        .await
        .map_err(|e| e.to_string())?
    {
        if let Value::Array(a) = data {
            config.insert(name, a);
        }
    }
    let repo = Repository::build(&config);
    let anonymous_name = config
        .get("user.settings")
        .and_then(|c| c.get("anonymous"))
        .and_then(rupal_typed_data::php::to_string)
        .unwrap_or_else(|| "Anonymous".into());
    let filter_config = rupal_page::PageConfig {
        objects: config
            .iter()
            .filter(|(n, _)| n.starts_with("filter."))
            .map(|(n, a)| (n.clone(), a.clone()))
            .collect(),
        ..rupal_page::PageConfig::default()
    };
    Ok(Env {
        conn,
        account,
        repo,
        base,
        filter_config,
        anonymous_name,
        public_files_url: format!("/{}", public.trim_matches('/')),
        cacheability: CacheableMetadata::new(),
        // The request's hook registry: node grant modules apply to JSON:API
        // as to the HTML routes (security review S-02).
        snapshot: rupal_kernel::RequestContext::with(|c| std::sync::Arc::clone(&c.snapshot)),
    })
}

/// Handles one request.
pub async fn handle(op: Op, req: &ApiRequest) -> ApiResponse {
    // A router exception on a JSON:API path: `DefaultExceptionSubscriber`.
    if let Some(e) = &req.exception {
        let mut r = error_response(req, &JsonApiError::routing(e.status, &e.message));
        r.headers.extend(e.headers.iter().cloned());
        return r;
    }
    if op == Op::FileUpload {
        return crate::upload::handle(req).await;
    }
    match run(op, req).await {
        Ok(r) => r,
        Err(e) => error_response(req, &challenge_access_denied(req, e).await),
    }
}

/// `AuthenticationSubscriber::onExceptionSendChallenge()` (priority 75,
/// before JSON:API's `DefaultExceptionSubscriber`): every
/// `AccessDeniedHttpException` (an entity access denial, a route access
/// check, a filter on a field the user may not filter by) of a request that
/// no authentication provider applies to becomes basic_auth's 401 on a
/// route that accepts it (JSON:API routes accept every provider). Every 403
/// of JSON:API is such an exception.
async fn challenge_access_denied(req: &ApiRequest, e: JsonApiError) -> JsonApiError {
    if e.status != 403 {
        return e;
    }
    match crate::write::challenge(req).await {
        Ok(Some(challenge)) => JsonApiError {
            routing: e.routing,
            ..challenge
        },
        Ok(None) => e,
        Err(err) => err,
    }
}

fn s(v: Option<&Value>) -> String {
    v.and_then(rupal_typed_data::php::to_string)
        .unwrap_or_default()
}

struct Omitted(Vec<(JsonApiError, String)>);

fn push_omitted_meta(doc: &mut PhpArray, omitted: &Omitted) {
    if omitted.0.is_empty() {
        return;
    }
    let mut links = PhpArray::new();
    links.insert(
        "help",
        href("https://www.drupal.org/docs/8/modules/json-api/filtering#filters-access-control"),
    );
    for (e, via) in &omitted.0 {
        let mut meta = PhpArray::new();
        meta.insert("rel", Value::str("item"));
        meta.insert("detail", Value::str(&e.detail));
        let mut l = PhpArray::new();
        l.insert("href", Value::str(via));
        l.insert("meta", Value::Array(meta));
        links.insert(document::omitted_link_key(via).as_str(), Value::Array(l));
    }
    let mut o = PhpArray::new();
    o.insert(
        "detail",
        Value::str("Some resources have been omitted because of insufficient authorization."),
    );
    o.insert("links", Value::Array(links));
    let mut meta = match doc.get("meta") {
        Some(Value::Array(m)) => m.clone(),
        _ => PhpArray::new(),
    };
    meta.insert("omitted", Value::Array(o));
    doc.insert("meta", Value::Array(meta));
}

/// `IncludeResolver::resolve()`: the included resource objects.
async fn includes(
    env: &mut Env<'_>,
    primary: &[(ResourceType, Entity)],
    params: &Params,
    omitted: &mut Omitted,
) -> Result<Vec<Value>, JsonApiError> {
    let mut out: Vec<Value> = Vec::new();
    // IncludedData::deduplicate(): within the included data only; a primary
    // resource that is also a target (a term's parent in the same
    // collection) is included again, like PHP.
    let mut seen: Vec<(String, String)> = Vec::new();
    for path in &params.include {
        let mut current: Vec<(ResourceType, Entity)> = primary.to_vec();
        for part in path.split('.') {
            let mut next = Vec::new();
            for (rt, entity) in &current {
                let Some(field) = rt.public_field(part).filter(|f| f.relationship).cloned() else {
                    let names = rt.relationship_names().join(", ");
                    return Err(JsonApiError::new(
                        400,
                        format!(
                            "`{part}` is not a valid relationship field name. Possible values: {names}."
                        ),
                    ));
                };
                let targets = env
                    .targets(rt, &field, entity)
                    .await
                    .map_err(|e| JsonApiError::new(500, e))?;
                for (target_type, target) in targets {
                    let Some(trt) = env.target_resource_type(&target_type, &target) else {
                        continue;
                    };
                    let key = (trt.type_name.clone(), uuid_of(&target));
                    match env
                        .access_checked(&trt, target.clone(), &params.fields)
                        .await
                        .map_err(|e| JsonApiError::new(500, e))?
                    {
                        Item::Object(v, _, _) => {
                            if !seen.contains(&key) {
                                seen.push(key);
                                out.push(v);
                            }
                            next.push((trt, target));
                        }
                        Item::Denied(e, via) => {
                            if !omitted.0.iter().any(|(_, v)| *v == via) {
                                omitted.0.push((e, via));
                            }
                        }
                    }
                }
            }
            current = next;
        }
    }
    Ok(out)
}

fn uuid_of(e: &Entity) -> String {
    match e {
        Entity::Content(c) => c
            .get_value("uuid", "value")
            .and_then(rupal_database::Value::to_php_string)
            .unwrap_or_default(),
        Entity::Config(c) => s(c.get("uuid")),
    }
}

fn top(data: Value) -> PhpArray {
    let mut doc = PhpArray::new();
    doc.insert("jsonapi", document::jsonapi_member());
    doc.insert("data", data);
    doc
}

fn finish(
    mut doc: PhpArray,
    included: Option<Vec<Value>>,
    omitted: &Omitted,
    links: PhpArray,
) -> Value {
    // `normalize($includes)->omitIfEmpty()`: no `included` member when
    // nothing was included (`field_tags?include=parent` of root terms).
    if let Some(inc) = included.filter(|i| !i.is_empty()) {
        let mut list = PhpArray::new();
        for v in inc {
            list.push(v);
        }
        doc.insert("included", Value::Array(list));
    }
    push_omitted_meta(&mut doc, omitted);
    let mut keys: Vec<(String, Value)> = links
        .iter()
        .map(|(k, v)| {
            (
                String::from_utf8_lossy(&k.to_php_string()).into_owned(),
                v.clone(),
            )
        })
        .collect();
    keys.sort_by(|a, b| a.0.cmp(&b.0));
    let mut sorted = PhpArray::new();
    for (k, v) in keys {
        sorted.insert(k.as_str(), v);
    }
    doc.insert("links", Value::Array(sorted));
    Value::Array(doc)
}

async fn run(op: Op, req: &ApiRequest) -> Result<ApiResponse, JsonApiError> {
    let ierr = |e: String| JsonApiError::new(500, e);
    let mut env = env(req).await.map_err(ierr)?;
    let request_uri = document::request_uri(&req.scheme_and_http_host, &req.path, &req.raw_query);
    // `JsonApiRequestValidator::onRequest()` is a request event after
    // routing: route access and the `{entity}` converter's 404 come first.
    // The controller parses the JSON:API parameters after both.
    let invalid = crate::request_validator::validate_query_params(
        &req.request.query,
        &format!("{}{}", req.scheme_and_http_host, req.path),
    );
    let converts_entity = matches!(op, Op::Individual | Op::Related | Op::Relationship);
    // Only a collection reads `page` (`OffsetPage`): PHP answers an
    // individual, related or relationship route with an invalid
    // `page[offset]` or `page[limit]` as if there were none.
    let parsed = if converts_entity && req.request.query.contains_key("page") {
        let mut query = req.request.query.clone();
        query.remove("page");
        query::parse(&query)
    } else {
        query::parse(&req.request.query)
    };
    // ResourceVersionRouteEnhancer (routing) for collections.
    if op == Op::Collection
        && let Some(rt) = req
            .route
            .default("resource_type")
            .and_then(Value::as_str)
            .and_then(|n| env.repo.get(n))
    {
        crate::revisions::check_collection(rt, &req.request.query)?;
    }
    let params = if converts_entity {
        parsed.clone().unwrap_or_default()
    } else {
        if let Some(e) = invalid.clone() {
            return Err(e);
        }
        parsed.clone()?
    };
    if op == Op::EntryPoint {
        env.cacheability
            .add_contexts(&["user.roles:authenticated".to_owned()]);
        env.cacheability
            .add_tags(&["jsonapi_resource_types".to_owned()]);
        if req.account.is_authenticated() {
            // The `me` link: per user.
            env.cacheability.add_contexts(&["user".to_owned()]);
        }
        let mut links = PhpArray::new();
        for t in &env.repo.types {
            links.insert(
                t.type_name.as_str(),
                href(&format!("{}/jsonapi/{}", env.base, t.path)),
            );
        }
        links.insert("self", href(&format!("{}/jsonapi", env.base)));
        let mut keys: Vec<(String, Value)> = links
            .iter()
            .map(|(k, v)| {
                (
                    String::from_utf8_lossy(&k.to_php_string()).into_owned(),
                    v.clone(),
                )
            })
            .collect();
        keys.sort_by(|a, b| a.0.cmp(&b.0));
        let mut sorted = PhpArray::new();
        for (k, v) in keys {
            sorted.insert(k.as_str(), v);
        }
        let mut doc = top(Value::Array(PhpArray::new()));
        if req.account.is_authenticated() {
            let uuid = env
                .conn
                .fetch_field(
                    "SELECT [uuid] FROM {users} WHERE [uid] = :uid",
                    &rupal_database::args![":uid" => i64::try_from(req.account.id()).unwrap_or(0)],
                )
                .await
                .map_err(|e| ierr(e.to_string()))?
                .and_then(|v| v.to_php_string())
                .unwrap_or_default();
            let mut m = PhpArray::new();
            m.insert("id", Value::str(&uuid));
            let mut me = PhpArray::new();
            me.insert("meta", Value::Array(m));
            me.insert(
                "href",
                Value::str(&format!("{}/jsonapi/user/user/{uuid}", env.base)),
            );
            let mut l = PhpArray::new();
            l.insert("me", Value::Array(me));
            let mut meta = PhpArray::new();
            meta.insert("links", Value::Array(l));
            doc.insert("meta", Value::Array(meta));
        }
        doc.insert("links", Value::Array(sorted));
        return Ok(json_response(200, &Value::Array(doc), env.cacheability));
    }
    let type_name = req
        .route
        .default("resource_type")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let Some(rt) = env.repo.get(&type_name).cloned() else {
        return Err(JsonApiError::new(404, "Unknown resource type."));
    };
    let mut omitted = Omitted(Vec::new());
    if op == Op::Collection {
        let mut entities = env.collection(&rt, &params).await?;
        let has_next = entities.len() as u64 > params.limit;
        if has_next {
            entities.pop();
        }
        let mut data = PhpArray::new();
        let mut primary = Vec::new();
        for e in entities {
            let erts = env
                .target_resource_type(&rt.entity_type_id, &e)
                .unwrap_or_else(|| rt.clone());
            match env
                .access_checked(&erts, e.clone(), &params.fields)
                .await
                .map_err(ierr)?
            {
                Item::Object(v, _, _) => {
                    data.push(v);
                    primary.push((erts, e));
                }
                Item::Denied(err, via) => omitted.0.push((err, via)),
            }
        }
        let included = if params.include.is_empty() {
            None
        } else {
            Some(includes(&mut env, &primary, &params, &mut omitted).await?)
        };
        let mut links = PhpArray::new();
        links.insert("self", href(&request_uri));
        let base = format!("{}{}", req.scheme_and_http_host, req.path);
        let page_link = |offset: u64| {
            let mut q = req.request.query.clone();
            let mut page = PhpArray::new();
            page.insert("offset", Value::Int(i64::try_from(offset).unwrap_or(0)));
            page.insert(
                "limit",
                Value::Int(i64::try_from(params.limit).unwrap_or(0)),
            );
            q.insert("page", Value::Array(page));
            format!("{base}?{}", document::build_query(&q))
        };
        if has_next {
            links.insert("next", href(&page_link(params.offset + params.limit)));
        }
        if params.offset > 0 {
            links.insert("first", href(&page_link(0)));
            links.insert(
                "prev",
                href(&page_link(params.offset.saturating_sub(params.limit))),
            );
        }
        let doc = finish(top(Value::Array(data)), included, &omitted, links);
        return Ok(json_response(200, &doc, env.cacheability));
    }
    // Individual, related, relationship: `{entity}` by UUID.
    let uuid = s(req.request.raw_parameters.get("entity"));
    let entity = env
        .load_by_uuid(&rt.entity_type_id, &uuid)
        .await
        .map_err(ierr)?;
    let Some(entity) = entity else {
        let route_path = req.route.path().to_owned();
        return Err(JsonApiError::routing(
            404,
            format!(
                "The \"entity\" parameter was not converted for the path \"{route_path}\" (route name: \"{}\")",
                req.route_name
            ),
        ));
    };
    // ResourceVersionRouteEnhancer: the requested revision (routing errors).
    let ert = env
        .target_resource_type(&rt.entity_type_id, &entity)
        .unwrap_or_else(|| rt.clone());
    let (entity, non_default) =
        crate::revisions::negotiate(&env, &ert, entity, &req.request.query).await?;
    if let Some(e) = invalid {
        return Err(e);
    }
    let params = parsed?;
    // EntityAccessChecker::checkEntityAccess() of a non-default revision:
    // `view all revisions` too.
    if non_default {
        crate::revisions::check_revision_access(&mut env, &ert, &entity).await?;
    }
    if op == Op::Individual {
        let item = env
            .access_checked(&ert, entity.clone(), &params.fields)
            .await
            .map_err(ierr)?;
        let v = match item {
            Item::Object(v, _, _) if non_default => crate::revisions::with_latest_version_link(v),
            Item::Object(v, _, _) => v,
            Item::Denied(e, _) => return Err(e),
        };
        let included = if params.include.is_empty() {
            None
        } else {
            Some(includes(&mut env, &[(ert.clone(), entity)], &params, &mut omitted).await?)
        };
        let mut links = PhpArray::new();
        links.insert("self", href(&request_uri));
        let doc = finish(top(v), included, &omitted, links);
        return Ok(json_response(200, &doc, env.cacheability));
    }
    let related = s(req.route.default("related"));
    let Some(field) = ert.public_field(&related).cloned() else {
        return Err(JsonApiError::new(404, "Unknown relationship."));
    };
    // The host entity must be viewable (RelationshipRouteAccessCheck:
    // `checkEntityAccess()` without the `view label` fallback): a route
    // access denial with the route check's message.
    match env.entity_view_access(&entity).await.map_err(ierr)? {
        Some(access) if !access.is_allowed() => {
            let mut detail =
                "The current user is not allowed to view this relationship.".to_owned();
            if let Some(r) = access.reason().filter(|r| !r.is_empty()) {
                detail.push(' ');
                detail.push_str(r);
            }
            return Err(JsonApiError::routing(403, detail));
        }
        Some(_) => {}
        None => {
            if let Item::Denied(e, _) = env
                .access_checked(&ert, entity.clone(), &BTreeMap::new())
                .await
                .map_err(ierr)?
            {
                return Err(e);
            }
        }
    }
    // ... and the relationship field must be viewable: PHP's route access
    // check denies the route (security review S-04).
    if !env
        .field_view_access(&ert, &entity, &field.internal)
        .await
        .map_err(ierr)?
    {
        return Err(JsonApiError::routing(
            403,
            "The current user is not allowed to view this relationship.",
        ));
    }
    if op == Op::Relationship {
        let Entity::Content(_) = &entity else {
            return Err(JsonApiError::new(404, "Unknown relationship."));
        };
        let mut only = BTreeMap::new();
        only.insert(ert.type_name.clone(), vec![field.public.clone()]);
        let normalized = match env
            .access_checked(&ert, entity.clone(), &only)
            .await
            .map_err(ierr)?
        {
            Item::Object(v, _, _) => v,
            Item::Denied(e, _) => return Err(e),
        };
        let rel = normalized
            .get("relationships")
            .and_then(|r| r.get(field.public.as_str()))
            .cloned()
            .unwrap_or(Value::Null);
        let data = rel.get("data").cloned().unwrap_or(Value::Null);
        let related_href = rel
            .get("links")
            .and_then(|l| l.get("related"))
            .cloned()
            .unwrap_or(Value::Null);
        let mut links = PhpArray::new();
        links.insert("related", related_href);
        links.insert("self", href(&request_uri));
        let mut doc = top(data);
        doc.insert("links", Value::Array(links));
        return Ok(json_response(200, &Value::Array(doc), env.cacheability));
    }
    // Related.
    let targets = env.targets(&ert, &field, &entity).await.map_err(ierr)?;
    let mut list = PhpArray::new();
    let mut primary = Vec::new();
    for (target_type, target) in targets {
        let Some(trt) = env.target_resource_type(&target_type, &target) else {
            continue;
        };
        match env
            .access_checked(&trt, target.clone(), &params.fields)
            .await
            .map_err(ierr)?
        {
            Item::Object(v, _, _) => {
                list.push(v);
                primary.push((trt, target));
            }
            Item::Denied(e, via) => omitted.0.push((e, via)),
        }
    }
    let data = if field.has_one {
        list.iter().next().map_or(Value::Null, |(_, v)| v.clone())
    } else {
        Value::Array(list)
    };
    let included = if params.include.is_empty() {
        None
    } else {
        Some(includes(&mut env, &primary, &params, &mut omitted).await?)
    };
    let mut links = PhpArray::new();
    links.insert("self", href(&request_uri));
    let doc = finish(top(data), included, &omitted, links);
    Ok(json_response(200, &doc, env.cacheability))
}
