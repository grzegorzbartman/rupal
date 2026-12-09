//! The media type list: `MediaTypeListBuilder`
//! (`entity.media_type.collection`, `/admin/structure/media`).

use std::borrow::Cow;

use rupal_form::admin_elements::{operations_element, table_element};
use rupal_form::php::{self, t as tr};
use rupal_page::controller::{Controller, ControllerDefinition, HtmlController};
use rupal_page::{MainContent, PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};

use crate::{arr, list};

const COLLECTION: &str = "/admin/structure/media";

fn route_url(
    route: &str,
    params: &[(&str, &str)],
    query: Option<(&str, &str)>,
) -> rupal_routing::Url {
    let mut p = PhpArray::new();
    for (k, v) in params {
        p.insert(*k, Value::str(v));
    }
    let mut options = PhpArray::new();
    if let Some((k, v)) = query {
        options.insert("query", Value::Array(arr(&[(k, Value::str(v))])));
    }
    rupal_routing::Url::from_route(route, p, options)
}

fn operation(title: &str, url: &rupal_routing::Url, attributes: Option<PhpArray>) -> Value {
    let mut item = arr(&[
        ("title", tr(title, &[])),
        ("url", rupal_theme::values::url_value(url)),
    ]);
    if let Some(a) = attributes {
        item.insert("attributes", Value::Array(a));
    }
    Value::Array(item)
}

/// The media types (`media.type.*`) sorted like `ConfigEntityBase::sort()`
/// (no weight: by label).
pub fn media_types(ctx: &PageContext) -> Vec<(String, PhpArray)> {
    let mut types: Vec<(String, PhpArray)> = ctx
        .config
        .with_prefix("media.type.")
        .map(|(k, v)| (k.trim_start_matches("media.type.").to_owned(), v.clone()))
        .collect();
    types.sort_by_key(|(_, v)| {
        v.get("label")
            .map(php::to_str)
            .unwrap_or_default()
            .to_lowercase()
    });
    types
}

/// The operations of a media type (`EntityListBuilder::getOperations()`:
/// edit 10, the Field UI links 15/20/25, manage permissions 50, delete
/// 100).
fn operations(ctx: &PageContext, id: &str, label: &str) -> PhpArray {
    let account = &ctx.account;
    let mut ops: Vec<(i64, &str, Value)> = Vec::new();
    if account.has_permission("administer media types") {
        let mut url = route_url(
            "entity.media_type.edit_form",
            &[("media_type", id)],
            Some(("destination", COLLECTION)),
        );
        url.options.insert(
            "attributes",
            Value::Array(arr(&[("aria-label", Value::str(&format!("Edit {label}")))])),
        );
        ops.push((10, "edit", operation("Edit", &url, None)));
    }
    if ctx.module_exists("field_ui") {
        for (weight, key, title, route, permission) in [
            (
                15,
                "manage-fields",
                "Manage fields",
                "entity.media.field_ui_fields",
                "administer media fields",
            ),
            (
                20,
                "manage-form-display",
                "Manage form display",
                "entity.entity_form_display.media.default",
                "administer media form display",
            ),
            (
                25,
                "manage-display",
                "Manage display",
                "entity.entity_view_display_overview.media",
                "administer media display",
            ),
        ] {
            if account.has_permission(permission) {
                ops.push((
                    weight,
                    key,
                    operation(title, &route_url(route, &[("media_type", id)], None), None),
                ));
            }
        }
    }
    if account.has_permission("administer permissions") {
        ops.push((
            50,
            "manage-permissions",
            operation(
                "Manage permissions",
                &route_url(
                    "entity.media_type.entity_permissions_form",
                    &[("media_type", id)],
                    None,
                ),
                None,
            ),
        ));
    }
    if account.has_permission("administer media types") {
        let mut url = route_url(
            "entity.media_type.delete_form",
            &[("media_type", id)],
            Some(("destination", COLLECTION)),
        );
        url.options.insert(
            "attributes",
            Value::Array(arr(&[(
                "aria-label",
                Value::str(&format!("Delete {label}")),
            )])),
        );
        let options = rupal_page::json::encode(&Value::Array(arr(&[("width", Value::Int(880))])));
        ops.push((
            100,
            "delete",
            operation(
                "Delete",
                &url,
                Some(arr(&[
                    ("class", list(&["use-ajax"])),
                    ("data-dialog-type", Value::str("modal")),
                    ("data-dialog-options", Value::str(&options)),
                ])),
            ),
        ));
    }
    ops.sort_by_key(|(w, _, _)| *w);
    let mut links = PhpArray::new();
    for (_, k, v) in ops {
        links.insert(k, v);
    }
    links
}

/// `MediaTypeListBuilder::render()`.
fn type_list(ctx: &PageContext) -> PhpArray {
    let mut header = PhpArray::new();
    header.insert("title", tr("Name", &[]));
    header.insert(
        "description",
        Value::Array(arr(&[
            ("data", tr("Description", &[])),
            ("class", list(&["priority-medium"])),
        ])),
    );
    header.insert("operations", tr("Operations", &[]));
    let mut rows = PhpArray::new();
    for (id, t) in media_types(ctx) {
        let label = t.get("label").map(php::to_str).unwrap_or_default();
        let description = t.get("description").map(php::to_str).unwrap_or_default();
        let mut row = PhpArray::new();
        row.insert(
            "title",
            Value::Array(arr(&[
                ("data", Value::str(&label)),
                ("class", list(&["menu-label"])),
            ])),
        );
        row.insert(
            "description",
            Value::Array(arr(&[(
                "data",
                Value::Array(arr(&[("#markup", Value::str(&description))])),
            )])),
        );
        row.insert(
            "operations",
            Value::Array(arr(&[(
                "data",
                Value::Array(operations_element(operations(ctx, &id, &label), &ctx.theme)),
            )])),
        );
        rows.insert(id.as_str(), Value::Array(row));
    }
    // `Url::fromRoute('entity.media_type.add_form')->toString()` (base
    // path `/`; shown only without media types).
    let empty = tr(
        "No media types available. <a href=\":url\">Add media type</a>.",
        &[(":url", Value::str("/admin/structure/media/add"))],
    );
    let mut table = table_element(header, rows, empty, PhpArray::new(), &ctx.theme);
    table.insert("#title", tr("Media types", &[]));
    table.insert(
        "#cache",
        Value::Array(arr(&[
            ("contexts", Value::Array(PhpArray::new())),
            ("tags", list(&["config:media_type_list"])),
        ])),
    );
    arr(&[("table", Value::Array(table))])
}

/// `entity_list.media_type` (`entity.media_type.collection`).
#[plugin(Controller, id = "entity_list.media_type", definition = ControllerDefinition {
    callable: Cow::Borrowed("entity_list.media_type"),
})]
#[derive(Debug)]
pub struct MediaTypeListController;

impl CreatePlugin<Controller> for MediaTypeListController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for MediaTypeListController {
    fn main_content(&self, ctx: &PageContext) -> Result<MainContent, PageError> {
        Ok(MainContent {
            element: rupal_render::Element::from_php(&type_list(ctx))?,
            title: None,
            parameters: Vec::new(),
        })
    }
}
