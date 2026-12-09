//! `Routes::routes()`: the JSON:API routes of each resource type
//! (`jsonapi.<type>.collection`, `.individual`, `.<field>.related`,
//! `.<field>.relationship.get`) and the entry point `jsonapi.resource_list`.
//!
//! Differences to PHP: the routes carry no `_format`
//! and `_content_type_format` requirements (PHP's `FormatSetter` middleware
//! makes every `/jsonapi` request `api_json`; Rupal's router sees no format)
//! and no `parameters` option (the controller converts `{entity}` by UUID
//! and answers the JSON:API 404 itself). Write routes are not added.

use rupal_php_compat::{PhpArray, Value};
use rupal_routing::{Route, RouteCollection, RouteDefinition, RouteName};

use crate::resource_type::Repository;

/// The `_controller` of the collection routes.
pub const GET_COLLECTION: &str = "\\Drupal\\jsonapi\\Controller\\EntityResource::getCollection";
/// The `_controller` of the individual routes.
pub const GET_INDIVIDUAL: &str = "\\Drupal\\jsonapi\\Controller\\EntityResource::getIndividual";
/// The `_controller` of the related routes.
pub const GET_RELATED: &str = "\\Drupal\\jsonapi\\Controller\\EntityResource::getRelated";
/// The `_controller` of the relationship routes.
pub const GET_RELATIONSHIP: &str = "\\Drupal\\jsonapi\\Controller\\EntityResource::getRelationship";
/// The `_controller` of the entry point.
pub const ENTRY_POINT: &str = "\\Drupal\\jsonapi\\Controller\\EntryPoint::index";
/// The `_controller` of the collection POST routes.
pub const CREATE_INDIVIDUAL: &str =
    "\\Drupal\\jsonapi\\Controller\\EntityResource::createIndividual";
/// The `_controller` of the individual PATCH routes.
pub const PATCH_INDIVIDUAL: &str = "\\Drupal\\jsonapi\\Controller\\EntityResource::patchIndividual";
/// The `_controller` of the individual DELETE routes.
pub const DELETE_INDIVIDUAL: &str =
    "\\Drupal\\jsonapi\\Controller\\EntityResource::deleteIndividual";
/// The `_controller` of the relationship POST routes.
pub const ADD_TO_RELATIONSHIP: &str =
    "\\Drupal\\jsonapi\\Controller\\EntityResource::addToRelationshipData";
/// The `_controller` of the relationship PATCH routes.
pub const REPLACE_RELATIONSHIP: &str =
    "\\Drupal\\jsonapi\\Controller\\EntityResource::replaceRelationshipData";
/// The `_controller` of the relationship DELETE routes.
pub const REMOVE_FROM_RELATIONSHIP: &str =
    "\\Drupal\\jsonapi\\Controller\\EntityResource::removeFromRelationshipData";
/// The `_controller` of the file upload route for a new resource.
pub const FILE_UPLOAD_NEW: &str =
    "\\Drupal\\jsonapi\\Controller\\FileUpload::handleFileUploadForNewResource";
/// The `_controller` of the file upload route for an existing resource.
pub const FILE_UPLOAD_EXISTING: &str =
    "\\Drupal\\jsonapi\\Controller\\FileUpload::handleFileUploadForExistingResource";

fn route(path: &str, controller: &str, extra: &[(&str, &str)]) -> Option<Route> {
    route_with_methods(path, controller, extra, "GET", None)
}

/// A route; `content_type_format`: PHP's `_content_type_format` requirement
/// (`api_json` on every JSON:API route, `bin` on the upload routes). The
/// router checks it for methods with a body only (`ContentTypeHeaderMatcher`),
/// so the GET routes leave it out.
fn route_with_methods(
    path: &str,
    controller: &str,
    extra: &[(&str, &str)],
    method: &str,
    content_type_format: Option<&str>,
) -> Option<Route> {
    let mut defaults = PhpArray::new();
    defaults.insert("_controller", Value::str(controller));
    defaults.insert("_is_jsonapi", Value::Bool(true));
    for (k, v) in extra {
        defaults.insert(*k, Value::str(v));
    }
    Route::new(RouteDefinition {
        path: path.to_owned(),
        defaults,
        requirements: std::iter::once(("_access".to_owned(), "TRUE".to_owned()))
            .chain(content_type_format.map(|f| ("_content_type_format".to_owned(), f.to_owned())))
            .collect(),
        // Routes::routes(): every authentication provider (`_auth`); a
        // provider of a module that is not enabled never applies.
        options: {
            let mut o = PhpArray::new();
            let mut auth = PhpArray::new();
            auth.push(Value::str("basic_auth"));
            auth.push(Value::str("cookie"));
            o.insert("_auth", Value::Array(auth));
            o
        },
        methods: vec![method.to_owned()],
        ..RouteDefinition::default()
    })
    .ok()
}

/// Adds the read routes of every resource type and the entry point.
pub fn add_routes(repo: &Repository, collection: &mut RouteCollection) {
    let prefix = "/jsonapi";
    if let Some(r) = route(prefix, ENTRY_POINT, &[]) {
        collection.add(RouteName::new("jsonapi.resource_list"), r);
    }
    for t in &repo.types {
        let base = format!("{prefix}/{}", t.path);
        let name = format!("jsonapi.{}", t.type_name);
        let rt = [("resource_type", t.type_name.as_str())];
        // isMutable(): content entity types. The controllers check the route access themselves
        // (`_entity_create_access`, `_entity_access`,
        // `_jsonapi_relationship_field_access`, `_csrf_request_header_token`).
        let mutable = matches!(t.kind, crate::resource_type::Kind::Content(_));
        let json = Some("api_json");
        if let Some(r) = route(&base, GET_COLLECTION, &rt) {
            collection.add(RouteName::new(format!("{name}.collection")), r);
        }
        if mutable && let Some(r) = route_with_methods(&base, CREATE_INDIVIDUAL, &rt, "POST", json)
        {
            collection.add(RouteName::new(format!("{name}.collection.post")), r);
        }
        let individual = format!("{base}/{{entity}}");
        if let Some(r) = route(&individual, GET_INDIVIDUAL, &rt) {
            collection.add(RouteName::new(format!("{name}.individual")), r);
        }
        if mutable {
            if let Some(r) = route_with_methods(&individual, PATCH_INDIVIDUAL, &rt, "PATCH", json) {
                collection.add(RouteName::new(format!("{name}.individual.patch")), r);
            }
            if let Some(r) = route_with_methods(&individual, DELETE_INDIVIDUAL, &rt, "DELETE", json)
            {
                collection.add(RouteName::new(format!("{name}.individual.delete")), r);
            }
        }
        for field in t.relationship_names() {
            let extra = [
                ("resource_type", t.type_name.as_str()),
                ("related", field.as_str()),
            ];
            let path = format!("{base}/{{entity}}/relationships/{field}");
            if let Some(r) = route(&path, GET_RELATIONSHIP, &extra) {
                collection.add(
                    RouteName::new(format!("{name}.{field}.relationship.get")),
                    r,
                );
            }
            if mutable {
                for (method, controller) in [
                    ("POST", ADD_TO_RELATIONSHIP),
                    ("PATCH", REPLACE_RELATIONSHIP),
                    ("DELETE", REMOVE_FROM_RELATIONSHIP),
                ] {
                    if let Some(r) = route_with_methods(&path, controller, &extra, method, json) {
                        collection.add(
                            RouteName::new(format!(
                                "{name}.{field}.relationship.{}",
                                method.to_ascii_lowercase()
                            )),
                            r,
                        );
                    }
                }
            }
            if let Some(r) = route(&format!("{base}/{{entity}}/{field}"), GET_RELATED, &extra) {
                collection.add(RouteName::new(format!("{name}.{field}.related")), r);
            }
        }
    }
    // getFileUploadRoutesForResourceType(): POST routes of the mutable
    // (content) resource types with a file field, added after the others.
    // `crate::upload`; a GET of `/{uuid}/{name}` is their 405.
    for t in &repo.types {
        let has_file_field = matches!(t.kind, crate::resource_type::Kind::Content(_))
            && t.fields
                .iter()
                .any(|f| f.relationship && f.target_type.as_deref() == Some("file"));
        if !has_file_field {
            continue;
        }
        let base = format!("{prefix}/{}", t.path);
        let name = format!("jsonapi.{}.file_upload", t.type_name);
        let rt = [("resource_type", t.type_name.as_str())];
        if let Some(r) = route_with_methods(
            &format!("{base}/{{file_field_name}}"),
            FILE_UPLOAD_NEW,
            &rt,
            "POST",
            Some("bin"),
        ) {
            collection.add(RouteName::new(format!("{name}.new_resource")), r);
        }
        if let Some(r) = route_with_methods(
            &format!("{base}/{{entity}}/{{file_field_name}}"),
            FILE_UPLOAD_EXISTING,
            &rt,
            "POST",
            Some("bin"),
        ) {
            collection.add(RouteName::new(format!("{name}.existing_resource")), r);
        }
    }
}

inventory::submit! { rupal_page::hooks::RouteConfigPrefix("core.extension") }
inventory::submit! { rupal_page::hooks::RouteConfigPrefix("node.type.") }
inventory::submit! { rupal_page::hooks::RouteConfigPrefix("taxonomy.vocabulary.") }
inventory::submit! { rupal_page::hooks::RouteConfigPrefix("block_content.type.") }
inventory::submit! { rupal_page::hooks::RouteConfigPrefix("field.field.") }
inventory::submit! { rupal_page::hooks::RouteConfigPrefix("field.storage.") }

/// `Routes::routes()` (a `route_callbacks` entry of `jsonapi.routing.yml`).
#[rupal_hook::hook(rupal_page::hooks::RoutesAlter)]
pub fn routes_alter(args: &mut rupal_page::hooks::RoutesAlterArgs<'_>) {
    let enabled = args
        .config
        .get("core.extension")
        .and_then(|c| c.get("module"))
        .and_then(|m| match m {
            Value::Array(a) => Some(a.get("jsonapi").is_some()),
            _ => None,
        })
        .unwrap_or(false);
    if !enabled {
        return;
    }
    let repo = Repository::build(args.config);
    add_routes(&repo, args.collection);
}

// `JsonapiHooks`: `Routes::rebuild()` on a bundle create or delete and on a
// field storage or field create or delete.
inventory::submit! {
    rupal_page::hooks::RouterRebuildConfig {
        module: "jsonapi",
        prefixes: rupal_page::hooks::BUNDLE_CONFIG_PREFIXES,
        needs: rupal_page::hooks::RouterRebuildConfig::created_or_deleted,
    }
}
inventory::submit! {
    rupal_page::hooks::RouterRebuildConfig {
        module: "jsonapi",
        prefixes: &["field.storage.", "field.field."],
        needs: rupal_page::hooks::RouterRebuildConfig::created_or_deleted,
    }
}
