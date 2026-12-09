//! `ViewsUIController::reportPlugins()` (`views_ui.reports_plugins`,
//! `/admin/reports/views-plugins`): `Views::pluginList()`,
//! the display plugins (display, access, cache, exposed form, pager,
//! query, row, style) that the enabled views use, with their title, the
//! providing module and the views that use them (links to the edit page),
//! sorted by `type:name`.
//!
//! `ViewsUIController::reportFields()` (`views_ui.reports_fields`,
//! `/admin/reports/fields/views-fields`): the Field API
//! fields that the handlers of every view (enabled or not) use, with the
//! views that use them, sorted by field name.

use std::collections::BTreeMap;

use rupal_form::php::t;
use rupal_page::admin_list::{self, arr, list, text};
use rupal_page::controller::{ControllerRequest, ControllerResponse};
use rupal_page::{PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};

/// The plugin types of `ViewExecutable::getPluginTypes('plugin')` that a
/// display names.
const TYPES: [&str; 8] = [
    "access",
    "cache",
    "display",
    "exposed_form",
    "pager",
    "query",
    "row",
    "style",
];

/// The provider of a display plugin (`views` unless another core module
/// defines it).
#[must_use]
pub fn provider(kind: &str, id: &str) -> &'static str {
    match (kind, id) {
        ("access", "perm" | "role") => "user",
        ("row", "node_rss") => "node",
        ("row", "comment_rss") => "comment",
        ("style" | "display", "serializer" | "rest_export") => "rest",
        _ => "views",
    }
}

/// The title of a plugin (`PluginManager::getDefinitions()[$id]['title']`).
fn title(kind: &str, id: &str) -> String {
    crate::data::plugin_info::PLUGIN_INFO
        .get(kind)
        .map(|l| l.values())
        .unwrap_or_default()
        .into_iter()
        .find(|p| p.get("id").and_then(|v| v.as_str()) == Some(id))
        .and_then(|p| p.get("title").and_then(|v| v.as_str()))
        .map_or_else(|| id.to_owned(), str::to_owned)
}

/// One row of `Views::pluginList()`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginUse {
    /// The plugin type.
    pub kind: String,
    /// The plugin ID.
    pub id: String,
    /// The views that use it.
    pub views: Vec<String>,
}

/// `Views::pluginList()` of the given enabled views, keyed `type:name`.
#[must_use]
pub fn plugin_list(views: &[(String, PhpArray)]) -> BTreeMap<String, PluginUse> {
    let mut out: BTreeMap<String, PluginUse> = BTreeMap::new();
    for (view, v) in views {
        let Some(displays) = v.get("display").and_then(Value::as_array) else {
            continue;
        };
        for (_, d) in displays.iter() {
            let Some(d) = d.as_array() else { continue };
            let options = d.get("display_options").and_then(Value::as_array);
            for kind in TYPES {
                let name = if kind == "display" && d.get("display_plugin").is_some() {
                    text(d.get("display_plugin"))
                } else if let Some(p) =
                    options.and_then(|o| o.get(format!("{kind}_plugin").as_str()))
                {
                    text(Some(p))
                } else if let Some(p) = options
                    .and_then(|o| o.get(kind))
                    .and_then(Value::as_array)
                    .and_then(|k| k.get("type"))
                {
                    text(Some(p))
                } else {
                    continue;
                };
                let entry = out
                    .entry(format!("{kind}:{name}"))
                    .or_insert_with(|| PluginUse {
                        kind: kind.to_owned(),
                        id: name.clone(),
                        views: Vec::new(),
                    });
                if !entry.views.contains(view) {
                    entry.views.push(view.clone());
                }
            }
        }
    }
    out
}

async fn report(
    ctx: &PageContext,
    request: &ControllerRequest,
) -> Result<ControllerResponse, PageError> {
    let views: Vec<(String, PhpArray)> =
        admin_list::config_entities(&request.services.conn, "views.view.")
            .await?
            .into_iter()
            .filter(|(_, v)| admin_list::truthy(v.get("status")))
            .collect();
    let mut header = PhpArray::new();
    for h in ["Type", "Name", "Provided by", "Used in"] {
        header.push(t(h, &[]));
    }
    let mut rows = PhpArray::new();
    for (_, p) in plugin_list(&views) {
        let mut items = PhpArray::new();
        for view in &p.views {
            let url = admin_list::route_url("entity.view.edit_form", &[("view", view)], None);
            items.push(Value::Array(arr(&[
                ("#type", Value::str("link")),
                ("#title", Value::str(view)),
                ("#url", rupal_theme::values::url_value(&url)),
            ])));
        }
        let mut row = PhpArray::new();
        row.insert("type", Value::str(&p.kind));
        row.insert("title", Value::str(&title(&p.kind, &p.id)));
        row.insert("provider", Value::str(provider(&p.kind, &p.id)));
        row.insert(
            "views",
            Value::Array(arr(&[(
                "data",
                Value::Array(arr(&[
                    ("#theme", Value::str("item_list")),
                    ("#items", Value::Array(items)),
                    (
                        "#context",
                        Value::Array(arr(&[("list_style", Value::str("comma-list"))])),
                    ),
                ])),
            )])),
        );
        rows.push(Value::Array(row));
    }
    let mut table = admin_list::table(ctx, header, rows, t("There are no enabled views.", &[]));
    table.insert(
        "#cache",
        Value::Array(arr(&[
            ("tags", list(&["config:view_list"])),
            ("max-age", Value::Int(0)),
        ])),
    );
    admin_list::page(&table)
}

/// The handler types of `ViewExecutable::getHandlerTypes()`.
const HANDLER_TYPES: [&str; 8] = [
    "field",
    "argument",
    "sort",
    "filter",
    "relationship",
    "header",
    "footer",
    "empty",
];

/// The Field API field of a handler item: the views data of a configurable
/// field's table (`<entity type>[_revision]__<field name>`,
/// `FieldViewsDataProvider`) names its `field_name` for the field, its
/// column handlers and `delta`; the dedicated tables of base fields
/// (`user__roles`) have none. `storages` holds the `<entity type>.<field>`
/// of the field storage configs.
#[must_use]
pub fn item_field_name(item: &PhpArray, storages: &[String]) -> Option<String> {
    let table = rupal_form::php::str_of(item, "table");
    let (entity, field_name) = table.split_once("__")?;
    let entity = entity.strip_suffix("_revision").unwrap_or(entity);
    storages
        .iter()
        .any(|s| *s == format!("{entity}.{field_name}"))
        .then(|| field_name.to_owned())
}

/// The field names and the views that use them (`$fields[$field_name]
/// [$view_id]`), field names sorted (`ksort()`), views in load order.
#[must_use]
pub fn fields_used(
    views: &[(String, PhpArray)],
    storages: &[String],
) -> BTreeMap<String, Vec<String>> {
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (id, view) in views {
        let Some(displays) = view.get("display").and_then(Value::as_array) else {
            continue;
        };
        for (display_id, _) in displays.iter() {
            let Some(d) = crate::summary::Display::new(view, &rupal_form::php::key_str(display_id))
            else {
                continue;
            };
            for kind in HANDLER_TYPES {
                for (_, item) in d.handlers(kind).iter() {
                    let Some(name) = item.as_array().and_then(|i| item_field_name(i, storages))
                    else {
                        continue;
                    };
                    let list = out.entry(name).or_default();
                    if !list.contains(id) {
                        list.push(id.clone());
                    }
                }
            }
        }
    }
    out
}

async fn report_fields(
    ctx: &PageContext,
    request: &ControllerRequest,
) -> Result<ControllerResponse, PageError> {
    let views = admin_list::config_entities(&request.services.conn, "views.view.").await?;
    let storages: Vec<String> =
        admin_list::config_entities(&request.services.conn, "field.storage.")
            .await?
            .into_iter()
            .map(|(id, _)| id)
            .collect();
    let mut header = PhpArray::new();
    for h in ["Field name", "Used in"] {
        header.push(t(h, &[]));
    }
    let mut rows = PhpArray::new();
    for (field_name, used) in fields_used(&views, &storages) {
        let mut items = PhpArray::new();
        for view in &used {
            let url = admin_list::route_url("entity.view.edit_form", &[("view", view)], None);
            items.push(Value::Array(arr(&[
                ("#type", Value::str("link")),
                ("#title", Value::str(view)),
                ("#url", rupal_theme::values::url_value(&url)),
            ])));
        }
        let name_cell = arr(&[(
            "data",
            Value::Array(arr(&[("#plain_text", Value::str(&field_name))])),
        )]);
        let used_cell = arr(&[(
            "data",
            Value::Array(arr(&[
                ("#theme", Value::str("item_list")),
                ("#items", Value::Array(items)),
                (
                    "#context",
                    Value::Array(arr(&[("list_style", Value::str("comma-list"))])),
                ),
            ])),
        )]);
        let mut data = PhpArray::new();
        data.push(Value::Array(name_cell));
        data.push(Value::Array(used_cell));
        rows.insert(
            field_name.as_str(),
            Value::Array(arr(&[("data", Value::Array(data))])),
        );
    }
    let table = admin_list::table(
        ctx,
        header,
        rows,
        t("No fields have been used in views yet.", &[]),
    );
    admin_list::page(&table)
}

rupal_page::request_controller!(
    /// `ViewsUIController::reportFields()`.
    ReportFieldsController,
    "Drupal\\views_ui\\Controller\\ViewsUIController.reportFields",
    |ctx, request| { report_fields(ctx, request).await }
);

rupal_page::request_controller!(
    /// `ViewsUIController::reportPlugins()`.
    ReportPluginsController,
    "Drupal\\views_ui\\Controller\\ViewsUIController.reportPlugins",
    |ctx, request| { report(ctx, request).await }
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugin_list_reads_display_plugins_and_options() {
        let display = arr(&[
            ("display_plugin", Value::str("page")),
            (
                "display_options",
                Value::Array(arr(&[
                    ("style", Value::Array(arr(&[("type", Value::str("table"))]))),
                    ("pager", Value::Array(arr(&[("type", Value::str("full"))]))),
                ])),
            ),
        ]);
        let view = arr(&[(
            "display",
            Value::Array(arr(&[("page_1", Value::Array(display))])),
        )]);
        let list = plugin_list(&[("content".to_owned(), view)]);
        let keys: Vec<&String> = list.keys().collect();
        assert_eq!(keys, ["display:page", "pager:full", "style:table"]);
        assert_eq!(title("style", "table"), "Table");
        assert_eq!(provider("access", "perm"), "user");
    }

    #[test]
    fn fields_used_reads_field_tables_of_every_display() {
        let item = |table: &str, field: &str| {
            Value::Array(arr(&[
                ("table", Value::str(table)),
                ("field", Value::str(field)),
            ]))
        };
        let default = arr(&[(
            "display_options",
            Value::Array(arr(&[(
                "fields",
                Value::Array(arr(&[
                    ("title", item("node_field_data", "title")),
                    ("field_tags", item("node__field_tags", "field_tags")),
                    // A base field's dedicated table: no `field_name`.
                    ("roles", item("user__roles", "roles_target_id")),
                ])),
            )])),
        )]);
        let page = arr(&[(
            "display_options",
            Value::Array(arr(&[
                (
                    "defaults",
                    Value::Array(arr(&[("arguments", Value::Bool(false))])),
                ),
                (
                    "arguments",
                    Value::Array(arr(&[("body_value", item("node__body", "body_value"))])),
                ),
            ])),
        )]);
        let view = arr(&[(
            "display",
            Value::Array(arr(&[
                ("default", Value::Array(default)),
                ("page_1", Value::Array(page)),
            ])),
        )]);
        let storages = ["node.field_tags".to_owned(), "node.body".to_owned()];
        let used = fields_used(
            &[("b_view".into(), view.clone()), ("a_view".into(), view)],
            &storages,
        );
        let keys: Vec<&String> = used.keys().collect();
        assert_eq!(keys, ["body", "field_tags"]);
        assert_eq!(used["field_tags"], ["b_view", "a_view"]);
    }
}
