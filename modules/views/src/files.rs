//! The rows of views on `file_managed` (the `files` view of the file
//! module: `/admin/content/files` and the usage page
//! `/admin/content/files/usage/{fid}`).
//!
//! The file entity fields (`filename` with `file_link`, `filemime`,
//! `filesize` with `file_size`, `status` with the custom boolean format,
//! `created`/`changed` with `timestamp`), the `entity_operations` field of
//! files (delete only) and the column plugins that read the result row:
//! `numeric` (the aggregated `SUM(file_usage.count)` with its plural and
//! the "Output this field as a custom link" rewrite), `standard`
//! (`file_usage.type`/`module`) and `entity_label` (the label of the
//! entity that uses the file, linked).

use std::collections::HashMap;

use rupal_component::html::escape;
use rupal_form::php;
use rupal_page::PageContext;
use rupal_php_compat::{PhpArray, Value};

use crate::executable::{ResultRow, ViewExecutable};
use crate::handlers::{Field, FieldPlugin};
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

fn markup(v: &str) -> PhpArray {
    arr(&[("#markup", s(v))])
}

/// One file entity.
#[derive(Debug, Clone, Default)]
pub struct FileRow {
    /// `fid`.
    pub fid: i64,
    /// `filename`.
    pub filename: String,
    /// `uri`.
    pub uri: String,
    /// `filemime`.
    pub filemime: String,
    /// `filesize`.
    pub filesize: i64,
    /// `status`.
    pub status: bool,
    /// `created`.
    pub created: i64,
    /// `changed`.
    pub changed: i64,
    /// `langcode`.
    pub langcode: String,
}

/// The label of an entity that uses a file (`EntityLabel::preRender()`).
#[derive(Debug, Clone)]
pub struct Referencer {
    /// `label()`.
    pub label: String,
    /// The canonical route and its parameter.
    pub route: &'static str,
    /// The route parameter name.
    pub parameter: &'static str,
    /// The entity language (the link's `hreflang`).
    pub langcode: String,
}

/// What the rows of a `file_managed` view print: the files by ID and the
/// referencing entities by (type, ID).
#[derive(Debug, Clone, Default)]
pub struct Loaded {
    /// The files.
    pub files: HashMap<i64, FileRow>,
    /// `loadedReferencers[$type][$id]`.
    pub referencers: HashMap<(String, String), Referencer>,
}

fn text(row: &rupal_database::Row, c: &str) -> String {
    row.get(c)
        .and_then(rupal_database::Value::to_php_string)
        .unwrap_or_default()
}

fn int(row: &rupal_database::Row, c: &str) -> i64 {
    row.get(c)
        .and_then(rupal_database::Value::as_i64)
        .unwrap_or(0)
}

/// The table, label column, canonical route and parameter of the entity
/// types an `entity_label` field can name.
fn entity_table(
    entity_type: &str,
) -> Option<(
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
)> {
    Some(match entity_type {
        "node" => (
            "node_field_data",
            "nid",
            "title",
            "entity.node.canonical",
            "node",
        ),
        "user" => (
            "users_field_data",
            "uid",
            "name",
            "entity.user.canonical",
            "user",
        ),
        "taxonomy_term" => (
            "taxonomy_term_field_data",
            "tid",
            "name",
            "entity.taxonomy_term.canonical",
            "taxonomy_term",
        ),
        "media" => (
            "media_field_data",
            "mid",
            "name",
            "entity.media.canonical",
            "media",
        ),
        "comment" => (
            "comment_field_data",
            "cid",
            "subject",
            "entity.comment.canonical",
            "comment",
        ),
        "block_content" => (
            "block_content_field_data",
            "id",
            "info",
            "entity.block_content.canonical",
            "block_content",
        ),
        _ => return None,
    })
}

/// Loads the files of the result rows and the entities their
/// `entity_label` fields name.
///
/// # Errors
///
/// A database error.
pub async fn load_rows(
    conn: &rupal_database::Connection,
    view: &ViewExecutable,
    rows: &[ResultRow],
) -> Result<Loaded, rupal_database::Error> {
    let mut out = Loaded::default();
    let mut ids: Vec<i64> = rows.iter().map(|r| r.id).collect();
    ids.sort_unstable();
    ids.dedup();
    if !ids.is_empty() {
        let mut q = conn.select("file_managed", Some("f"));
        q.fields(
            "f",
            &[
                "fid", "filename", "uri", "filemime", "filesize", "status", "created", "changed",
                "langcode",
            ],
        );
        q.condition(
            "f.fid",
            rupal_database::CondValue::list(ids.iter().copied()),
            "IN",
        );
        for row in conn.execute_select(&q).await? {
            let fid = int(&row, "fid");
            out.files.insert(
                fid,
                FileRow {
                    fid,
                    filename: text(&row, "filename"),
                    uri: text(&row, "uri"),
                    filemime: text(&row, "filemime"),
                    filesize: int(&row, "filesize"),
                    status: int(&row, "status") == 1,
                    created: int(&row, "created"),
                    changed: int(&row, "changed"),
                    langcode: text(&row, "langcode"),
                },
            );
        }
    }
    // EntityLabel::preRender(): the IDs per entity type of the rows.
    for f in view
        .fields
        .iter()
        .filter(|f| f.plugin == FieldPlugin::EntityLabel)
    {
        let (Some(id_alias), Some(type_alias)) = (f.field_alias.as_deref(), f.alias("type")) else {
            continue;
        };
        let mut per_type: HashMap<String, Vec<String>> = HashMap::new();
        for r in rows {
            if let (Some(t), Some(id)) = (r.value(type_alias), r.value(id_alias))
                && !t.is_empty()
            {
                per_type
                    .entry(t.to_owned())
                    .or_default()
                    .push(id.to_owned());
            }
        }
        for (entity_type, ids) in per_type {
            let Some((table, id_key, label, route, parameter)) = entity_table(&entity_type) else {
                continue;
            };
            let mut q = conn.select(table, Some("e"));
            q.fields("e", &[id_key, label, "langcode"]);
            q.condition(
                &format!("e.{id_key}"),
                rupal_database::CondValue::List(
                    ids.iter()
                        .map(|i| rupal_database::Value::Str(i.clone()))
                        .collect(),
                ),
                "IN",
            );
            q.condition("e.default_langcode", 1, "=");
            for row in conn.execute_select(&q).await? {
                out.referencers.insert(
                    (entity_type.clone(), int(&row, id_key).to_string()),
                    Referencer {
                        label: text(&row, label),
                        route,
                        parameter,
                        langcode: text(&row, "langcode"),
                    },
                );
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
use crate::fields::number_format;
use crate::fields::numeric;

/// `FieldPluginBase::renderAsLink()` of an `alter.path` that is an
/// internal path with `{{ field }}` tokens: `<a href="/path">text</a>`.
fn path_link(field: &Field, tokens: &[(String, String)], text: &str) -> Option<String> {
    let alter = match field.item.options.get("alter") {
        Some(Value::Array(a)) => a.clone(),
        _ => return None,
    };
    if !php::truthy(&alter, "make_link") {
        return None;
    }
    let mut path = php::to_str(alter.get("path").unwrap_or(&Value::Null));
    for (k, v) in tokens {
        path = path.replace(k.as_str(), v);
    }
    let path = format!("/{}", path.trim_start_matches('/'));
    Some(format!("<a href=\"{}\">{text}</a>", escape(&path)))
}

fn time_element(ctx: &PageContext, field: &Field, timestamp: i64) -> PhpArray {
    let settings = match field.item.options.get("settings") {
        Some(Value::Array(a)) => a.clone(),
        _ => PhpArray::new(),
    };
    let setting = |k: &str| php::to_str(settings.get(k).unwrap_or(&Value::Null));
    let tooltip = match settings.get("tooltip") {
        Some(Value::Array(t)) => t.clone(),
        _ => PhpArray::new(),
    };
    let kind = match setting("date_format") {
        k if k.is_empty() => "medium".to_owned(),
        k => k,
    };
    let fmt = |kind: &str, format: &str| {
        rupal_module_node::view::format_date(
            &ctx.config,
            timestamp,
            kind,
            format,
            &setting("timezone"),
        )
    };
    let mut attributes = arr(&[("datetime", s(&fmt("custom", "Y-m-d\\TH:i:sP")))]);
    let tooltip_kind = php::to_str(tooltip.get("date_format").unwrap_or(&Value::Null));
    if !tooltip_kind.is_empty() {
        let custom = php::to_str(tooltip.get("custom_date_format").unwrap_or(&Value::Null));
        attributes.insert("title", s(&fmt(&tooltip_kind, &custom)));
    }
    arr(&[
        ("#theme", s("time")),
        ("#attributes", Value::Array(attributes)),
        ("#text", s(&fmt(&kind, &setting("custom_date_format")))),
    ])
}

fn entity_field(ctx: &PageContext, field: &Field, file: &FileRow) -> Option<PhpArray> {
    let settings = match field.item.options.get("settings") {
        Some(Value::Array(a)) => a.clone(),
        _ => PhpArray::new(),
    };
    let formatter = field.item.text("type");
    Some(match field.item.field.as_str() {
        "fid" => markup(&file.fid.to_string()),
        // FileLinkFormatter (`file_link`, `link_to_file` TRUE).
        "filename" if formatter == "file_link" => markup(&format!(
            "<a href=\"{}\">{}</a>",
            escape(&rupal_module_file::theme::file_url(&file.uri)),
            escape(&file.filename)
        )),
        "filename" => markup(&escape(&file.filename)),
        "filemime" => markup(&escape(&file.filemime)),
        // FileSizeFormatter (`ByteSizeMarkup::create()`).
        #[allow(clippy::cast_precision_loss)]
        "filesize" => markup(&rupal_file::upload::format_size(file.filesize as f64)),
        // BooleanFormatter with the `custom` format.
        "status" => {
            let key = if file.status {
                "format_custom_true"
            } else {
                "format_custom_false"
            };
            let label = php::to_str(settings.get(key).unwrap_or(&Value::Null));
            markup(&rupal_component::xss::filter_admin(
                &label,
                &rupal_routing::default_filter_protocols(),
            ))
        }
        "created" => time_element(ctx, field, file.created),
        "changed" => time_element(ctx, field, file.changed),
        _ => return None,
    })
}

fn operations(ctx: &PageContext, file: &FileRow, destination: &str) -> PhpArray {
    let mut p = PhpArray::new();
    p.insert("file", Value::Int(file.fid));
    let langcode = if file.langcode.is_empty() {
        "en"
    } else {
        file.langcode.as_str()
    };
    let options = arr(&[
        ("language", s(langcode)),
        (
            "query",
            Value::Array(arr(&[("destination", s(destination))])),
        ),
        (
            "attributes",
            // `t('Delete @label')` as an attribute: escaped once.
            Value::Array(arr(&[(
                "aria-label",
                s(&rupal_string_translation::translate("Delete @label", "")
                    .replace("@label", &file.filename)),
            )])),
        ),
    ]);
    let url = rupal_routing::Url::from_route("entity.file.delete_form", p, options);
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
    let mut links = PhpArray::new();
    links.insert(
        "delete",
        Value::Array(arr(&[
            ("title", rupal_form::php::t("Delete", &[])),
            ("url", rupal_theme::values::url_value(&url)),
            ("attributes", Value::Array(dialog)),
        ])),
    );
    rupal_form::admin_elements::operations_element(links, &ctx.theme)
}

/// The field outputs of the rows (`NodeRow` stand-ins carry the file ID).
pub fn row_outputs(
    ctx: &PageContext,
    view: &ViewExecutable,
    rows: &[ResultRow],
    loaded: &Loaded,
    destination: &str,
) -> Vec<(NodeRow, Vec<(String, PhpArray)>)> {
    rows.iter()
        .filter_map(|row| {
            let file = loaded.files.get(&row.id)?;
            // The `{{ field }}` tokens of the rewrite: the plain value of
            // the previous fields (`fid`).
            let mut tokens: Vec<(String, String)> = Vec::new();
            let mut outputs = Vec::new();
            for f in &view.fields {
                let output = match f.plugin {
                    FieldPlugin::EntityField => {
                        let o = entity_field(ctx, f, file);
                        if f.item.field == "fid" {
                            tokens.push((format!("{{{{ {} }}}}", f.item.id), file.fid.to_string()));
                        }
                        o
                    }
                    FieldPlugin::EntityOperations => Some(operations(ctx, file, destination)),
                    FieldPlugin::Numeric => {
                        let v = numeric(
                            &f.item.options,
                            f.field_alias.as_deref().and_then(|a| row.value(a)),
                        );
                        let v = if v.is_empty() {
                            v
                        } else {
                            path_link(f, &tokens, &v).unwrap_or(v)
                        };
                        Some(markup(&v))
                    }
                    FieldPlugin::Standard => {
                        let v = f
                            .field_alias
                            .as_deref()
                            .and_then(|a| row.value(a))
                            .unwrap_or("");
                        Some(markup(&escape(v)))
                    }
                    FieldPlugin::EntityLabel => {
                        let id = f.field_alias.as_deref().and_then(|a| row.value(a));
                        let t = f.alias("type").and_then(|a| row.value(a));
                        let entity = match (t, id) {
                            (Some(t), Some(id)) => {
                                loaded.referencers.get(&(t.to_owned(), id.to_owned()))
                            }
                            _ => None,
                        };
                        Some(match entity {
                            None => PhpArray::new(),
                            Some(e) if php::truthy(&f.item.options, "link_to_entity") => {
                                let mut p = PhpArray::new();
                                p.insert(e.parameter, s(id.unwrap_or("")));
                                let url = rupal_routing::Url::from_route(
                                    e.route,
                                    p,
                                    arr(&[("language", s(&e.langcode))]),
                                );
                                arr(&[
                                    ("#type", s("link")),
                                    ("#title", s(&e.label)),
                                    ("#url", rupal_theme::values::url_value(&url)),
                                ])
                            }
                            Some(e) => markup(&escape(&e.label)),
                        })
                    }
                    _ => None,
                };
                if let Some(o) = output {
                    let published = (f.item.field == "status"
                        && f.plugin == FieldPlugin::EntityField)
                        .then_some(file.status);
                    outputs.push((
                        f.item.id.clone(),
                        field_theme(view, &f.item.id, o, published),
                    ));
                }
            }
            let stand_in = NodeRow {
                nid: file.fid,
                title: file.filename.clone(),
                langcode: file.langcode.clone(),
                ..NodeRow::default()
            };
            Some((stand_in, outputs))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn number_format_like_php() {
        assert_eq!(number_format(7.0, 0, ".", ","), "7");
        assert_eq!(number_format(1234567.0, 0, ".", ","), "1,234,567");
        assert_eq!(number_format(1234.5, 2, ".", ","), "1,234.50");
        assert_eq!(number_format(-0.0, 0, ".", ","), "0");
    }

    #[test]
    fn numeric_plural() {
        let mut o = PhpArray::new();
        o.insert("decimal", s("."));
        o.insert("separator", s(","));
        o.insert("format_plural", Value::Bool(true));
        o.insert("format_plural_string", s("@count place\u{3}@count places"));
        assert_eq!(numeric(&o, Some("7")), "7 places");
        assert_eq!(numeric(&o, Some("1")), "1 place");
        assert_eq!(numeric(&o, None), "0 places");
    }
}
