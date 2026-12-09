//! Block type pages: `BlockContentTypeListBuilder`
//! (`entity.block_content_type.collection`).

use std::borrow::Cow;

use rupal_form::admin_elements::{operations_element, table_element};
use rupal_form::php::{self, t as tr};
use rupal_page::controller::{Controller, ControllerDefinition, HtmlController};
use rupal_page::{MainContent, PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};

use crate::form::{arr, list};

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

/// The block types (`block_content.type.*`) sorted like
/// `ConfigEntityBase::sort()` (no weight: by label).
fn block_types(ctx: &PageContext) -> Vec<(String, PhpArray)> {
    let mut types: Vec<(String, PhpArray)> = ctx
        .config
        .with_prefix("block_content.type.")
        .map(|(k, v)| {
            (
                k.trim_start_matches("block_content.type.").to_owned(),
                v.clone(),
            )
        })
        .collect();
    types.sort_by_key(|(_, v)| {
        v.get("label")
            .map(php::to_str)
            .unwrap_or_default()
            .to_lowercase()
    });
    types
}

/// `BlockContentTypeListBuilder::render()`.
fn type_list(ctx: &PageContext) -> PhpArray {
    let mut header = PhpArray::new();
    header.insert("type", tr("Block type", &[]));
    header.insert("description", tr("Description", &[]));
    header.insert("operations", tr("Operations", &[]));
    let destination = "/admin/structure/block-content";
    let account = &ctx.account;
    let mut rows = PhpArray::new();
    for (id, t) in block_types(ctx) {
        let label = t.get("label").map(php::to_str).unwrap_or_default();
        let mut ops: Vec<(i64, &str, Value)> = Vec::new();
        // FieldUiHooks::entityOperation() (weights 15, 20, 25).
        if ctx.module_exists("field_ui") {
            for (weight, key, title, route, permission) in [
                (
                    15,
                    "manage-fields",
                    "Manage fields",
                    "entity.block_content.field_ui_fields",
                    "administer block_content fields",
                ),
                (
                    20,
                    "manage-form-display",
                    "Manage form display",
                    "entity.entity_form_display.block_content.default",
                    "administer block_content form display",
                ),
                (
                    25,
                    "manage-display",
                    "Manage display",
                    "entity.entity_view_display_overview.block_content",
                    "administer block_content display",
                ),
            ] {
                if account.has_permission(permission) {
                    ops.push((
                        weight,
                        key,
                        operation(
                            title,
                            &route_url(route, &[("block_content_type", &id)], None),
                            None,
                        ),
                    ));
                }
            }
        }
        if account.has_permission("administer block types") {
            let mut url = route_url(
                "entity.block_content_type.edit_form",
                &[("block_content_type", &id)],
                Some(("destination", destination)),
            );
            url.options.insert(
                "attributes",
                Value::Array(arr(&[("aria-label", Value::str(&format!("Edit {label}")))])),
            );
            ops.push((30, "edit", operation("Edit", &url, None)));
        }
        // UserHooks::entityOperation(): the bundle permissions form.
        if account.has_permission("administer permissions") {
            ops.push((
                50,
                "manage-permissions",
                operation(
                    "Manage permissions",
                    &route_url(
                        "entity.block_content_type.entity_permissions_form",
                        &[("block_content_type", &id)],
                        None,
                    ),
                    None,
                ),
            ));
        }
        if account.has_permission("administer block types") {
            let mut url = route_url(
                "entity.block_content_type.delete_form",
                &[("block_content_type", &id)],
                Some(("destination", destination)),
            );
            url.options.insert(
                "attributes",
                Value::Array(arr(&[(
                    "aria-label",
                    Value::str(&format!("Delete {label}")),
                )])),
            );
            let options =
                rupal_page::json::encode(&Value::Array(arr(&[("width", Value::Int(880))])));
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
        // `$entity->toLink(NULL, 'edit-form')->toString()`.
        let edit = route_url(
            "entity.block_content_type.edit_form",
            &[("block_content_type", &id)],
            None,
        );
        let description = t.get("description").map(php::to_str).unwrap_or_default();
        let mut row = PhpArray::new();
        row.insert(
            "type",
            Value::Array(arr(&[(
                "data",
                Value::Array(arr(&[
                    ("#type", Value::str("link")),
                    ("#title", Value::str(&label)),
                    ("#url", rupal_theme::values::url_value(&edit)),
                ])),
            )])),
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
                Value::Array(operations_element(links, &ctx.theme)),
            )])),
        );
        rows.insert(id.as_str(), Value::Array(row));
    }
    let empty = tr(
        "There are no @label yet.",
        &[("@label", Value::str("block types"))],
    );
    let mut table = table_element(header, rows, empty, PhpArray::new(), &ctx.theme);
    table.insert("#title", tr("Block types", &[]));
    table.insert(
        "#cache",
        Value::Array(arr(&[
            ("contexts", Value::Array(PhpArray::new())),
            ("tags", list(&["config:block_content_type_list"])),
        ])),
    );
    arr(&[("table", Value::Array(table))])
}

/// `entity_list.block_content_type` (`entity.block_content_type.collection`).
#[plugin(Controller, id = "entity_list.block_content_type", definition = ControllerDefinition {
    callable: Cow::Borrowed("entity_list.block_content_type"),
})]
#[derive(Debug)]
pub struct BlockContentTypeListController;

impl CreatePlugin<Controller> for BlockContentTypeListController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for BlockContentTypeListController {
    fn main_content(&self, ctx: &PageContext) -> Result<MainContent, PageError> {
        Ok(MainContent {
            element: rupal_render::Element::from_php(&type_list(ctx))?,
            title: None,
            parameters: Vec::new(),
        })
    }
}
