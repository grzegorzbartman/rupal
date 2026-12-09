//! The rows of views on `block_content_field_data` (the `block_content`
//! view of `/admin/content/block`): the
//! `info` (link to the entity), `type` (bundle label), `changed`
//! (`timestamp`) entity fields and the `entity_operations` field.

use std::collections::HashMap;

use rupal_form::php;
use rupal_page::PageContext;
use rupal_php_compat::{PhpArray, Value};

use crate::executable::ViewExecutable;
use crate::handlers::FieldPlugin;
use crate::render::{NodeRow, field_theme};

fn arr(pairs: &[(&str, Value)]) -> PhpArray {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    a
}

fn s(v: &str) -> Value {
    Value::str(v)
}

/// One content block of the result.
#[derive(Debug, Clone, Default)]
pub struct BlockContentRow {
    /// `id`.
    pub id: i64,
    /// `info`.
    pub info: String,
    /// `type`.
    pub bundle: String,
    /// `changed`.
    pub changed: i64,
    /// `langcode`.
    pub langcode: String,
}

/// Loads the content blocks of the result rows.
///
/// # Errors
///
/// A database error.
pub async fn load_rows(
    conn: &rupal_database::Connection,
    ids: &[i64],
) -> Result<HashMap<i64, BlockContentRow>, rupal_database::Error> {
    let mut out = HashMap::new();
    if ids.is_empty() {
        return Ok(out);
    }
    let mut q = conn.select("block_content_field_data", Some("b"));
    q.fields("b", &["id", "info", "type", "changed", "langcode"]);
    q.condition(
        "b.id",
        rupal_database::CondValue::list(ids.iter().copied()),
        "IN",
    );
    q.condition("b.default_langcode", 1, "=");
    for row in conn.execute_select(&q).await? {
        let get = |c: &str| row.get(c).cloned().unwrap_or(rupal_database::Value::Null);
        let text = |c: &str| get(c).to_php_string().unwrap_or_default();
        let id = get("id").as_i64().unwrap_or(0);
        out.insert(
            id,
            BlockContentRow {
                id,
                info: text("info"),
                bundle: text("type"),
                changed: get("changed").as_i64().unwrap_or(0),
                langcode: text("langcode"),
            },
        );
    }
    Ok(out)
}

/// `$block->toUrl($rel)` with the entity language and the operation
/// options.
fn entity_url(
    route: &str,
    row: &BlockContentRow,
    destination: Option<&str>,
    aria: Option<&str>,
) -> rupal_routing::Url {
    let mut p = PhpArray::new();
    p.insert("block_content", Value::Int(row.id));
    let langcode = if row.langcode.is_empty() {
        "en"
    } else {
        row.langcode.as_str()
    };
    let mut options = arr(&[("language", s(langcode))]);
    if let Some(d) = destination {
        options.insert("query", Value::Array(arr(&[("destination", s(d))])));
    }
    if let Some(a) = aria {
        options.insert("attributes", Value::Array(arr(&[("aria-label", s(a))])));
    }
    rupal_routing::Url::from_route(route, p, options)
}

fn operation(title: &str, url: &rupal_routing::Url, attributes: Option<PhpArray>) -> Value {
    let mut item = arr(&[
        ("title", rupal_form::php::t(title, &[])),
        ("url", rupal_theme::values::url_value(url)),
    ]);
    if let Some(a) = attributes {
        item.insert("attributes", Value::Array(a));
    }
    Value::Array(item)
}

fn field_output(
    ctx: &PageContext,
    view: &ViewExecutable,
    field_id: &str,
    plugin: FieldPlugin,
    row: &BlockContentRow,
    destination: &str,
) -> Option<PhpArray> {
    let field = view.fields.iter().find(|f| f.item.id == field_id)?;
    match plugin {
        FieldPlugin::EntityOperations => {
            let mut links = PhpArray::new();
            let edit = entity_url(
                "entity.block_content.edit_form",
                row,
                Some(destination),
                Some(&format!("Edit {}", row.info)),
            );
            links.insert("edit", operation("Edit", &edit, None));
            let delete = entity_url(
                "entity.block_content.delete_form",
                row,
                Some(destination),
                Some(&format!("Delete {}", row.info)),
            );
            let dialog = arr(&[
                ("class", php::list(&["use-ajax"])),
                ("data-dialog-type", s("modal")),
                (
                    "data-dialog-options",
                    s(&rupal_page::json::encode(&Value::Array(arr(&[(
                        "width",
                        Value::Int(880),
                    )])))),
                ),
            ]);
            links.insert("delete", operation("Delete", &delete, Some(dialog)));
            Some(rupal_form::admin_elements::operations_element(
                links, &ctx.theme,
            ))
        }
        FieldPlugin::EntityField => {
            let settings = match field.item.options.get("settings") {
                Some(Value::Array(a)) => a.clone(),
                _ => PhpArray::new(),
            };
            Some(match field.item.field.as_str() {
                "info" => {
                    if !php::truthy(&settings, "link_to_entity") {
                        return Some(arr(&[("#plain_text", s(&row.info))]));
                    }
                    let url = entity_url("entity.block_content.canonical", row, None, None);
                    arr(&[
                        ("#type", s("link")),
                        ("#title", s(&row.info)),
                        ("#url", rupal_theme::values::url_value(&url)),
                    ])
                }
                "type" => {
                    let label = ctx
                        .config
                        .string(&format!("block_content.type.{}", row.bundle), &["label"])
                        .unwrap_or_else(|| row.bundle.clone());
                    arr(&[("#plain_text", s(&label))])
                }
                "changed" => {
                    let fmt = |kind: &str, format: &str| {
                        rupal_module_node::view::format_date(
                            &ctx.config,
                            row.changed,
                            kind,
                            format,
                            "",
                        )
                    };
                    arr(&[
                        ("#theme", s("time")),
                        (
                            "#attributes",
                            Value::Array(arr(&[
                                ("datetime", s(&fmt("custom", "Y-m-d\\TH:i:sP"))),
                                ("title", s(&fmt("long", ""))),
                            ])),
                        ),
                        ("#text", s(&fmt("short", ""))),
                    ])
                }
                _ => return None,
            })
        }
        _ => None,
    }
}

/// The field outputs of the rows (`NodeRow` stand-ins carry the ID).
pub fn row_outputs(
    ctx: &PageContext,
    view: &ViewExecutable,
    rows: &[BlockContentRow],
    destination: &str,
) -> Vec<(NodeRow, Vec<(String, PhpArray)>)> {
    rows.iter()
        .map(|row| {
            let outputs = view
                .fields
                .iter()
                .filter_map(|f| {
                    let o = field_output(ctx, view, &f.item.id, f.plugin, row, destination)?;
                    Some((f.item.id.clone(), field_theme(view, &f.item.id, o, None)))
                })
                .collect();
            let stand_in = NodeRow {
                nid: row.id,
                title: row.info.clone(),
                langcode: row.langcode.clone(),
                ..NodeRow::default()
            };
            (stand_in, outputs)
        })
        .collect()
}
