//! Field rows of views on `taxonomy_term_field_data` (umami's
//! `recipe_collections` block): the `term_name` field
//! (`TermName`, an `EntityField` with the `string` formatter) of the terms
//! in the rendering language.

use std::collections::HashMap;

use rupal_page::PageContext;
use rupal_php_compat::{PhpArray, Value};

use crate::executable::ViewExecutable;
use crate::handlers::FieldPlugin;
use crate::render::{NodeRow, field_theme};

/// The term values that the fields print.
#[derive(Debug, Clone, Default)]
pub struct TermRow {
    /// `tid`.
    pub id: i64,
    /// `name` in the rendering language.
    pub name: String,
    /// The langcode of the rendered translation.
    pub langcode: String,
}

/// Loads the terms of the result in `langcode` (the translation when the
/// term has one, else the default translation: `EntityRepository::
/// getTranslationFromContext()`).
///
/// # Errors
///
/// A database error.
pub async fn load_rows(
    conn: &rupal_database::Connection,
    ids: &[i64],
    langcode: &str,
) -> Result<HashMap<i64, TermRow>, rupal_database::Error> {
    let mut out: HashMap<i64, TermRow> = HashMap::new();
    if ids.is_empty() {
        return Ok(out);
    }
    let mut q = conn.select("taxonomy_term_field_data", Some("t"));
    q.fields("t", &["tid", "name", "langcode", "default_langcode"]);
    q.condition(
        "t.tid",
        rupal_database::CondValue::list(ids.iter().copied()),
        "IN",
    );
    for row in conn.execute_select(&q).await? {
        let get = |c: &str| {
            row.columns()
                .iter()
                .find(|(k, _)| k == c)
                .map(|(_, v)| v.clone())
                .unwrap_or(rupal_database::Value::Null)
        };
        let text = |c: &str| get(c).to_php_string().unwrap_or_default();
        let id = get("tid").as_i64().unwrap_or(0);
        let lang = text("langcode");
        let is_default = get("default_langcode").as_i64() == Some(1);
        let wanted = lang == langcode;
        let replace = match out.get(&id) {
            None => wanted || is_default,
            Some(existing) => wanted && existing.langcode != langcode,
        };
        if replace {
            out.insert(
                id,
                TermRow {
                    id,
                    name: text("name"),
                    langcode: lang,
                },
            );
        }
    }
    Ok(out)
}

/// `EntityField::advancedRender()` of a term field: `name` with the
/// `string` formatter (`link_to_entity`: `$term->toUrl()` in the
/// translation's language).
fn field_output(view: &ViewExecutable, field_id: &str, row: &TermRow) -> Option<PhpArray> {
    let field = view.fields.iter().find(|f| f.item.id == field_id)?;
    if field.plugin != FieldPlugin::EntityField || field.item.field != "name" {
        return None;
    }
    let settings = match field.item.options.get("settings") {
        Some(Value::Array(a)) => a.clone(),
        _ => PhpArray::new(),
    };
    let mut context = PhpArray::new();
    context.insert("value", Value::str(&row.name));
    let mut value = PhpArray::new();
    value.insert("#type", Value::str("inline_template"));
    value.insert("#template", Value::str("{{ value|nl2br }}"));
    value.insert("#context", Value::Array(context));
    if !settings
        .get("link_to_entity")
        .is_some_and(rupal_typed_data::php::to_bool)
    {
        return Some(value);
    }
    let mut params = PhpArray::new();
    params.insert("taxonomy_term", Value::Int(row.id));
    let mut options = PhpArray::new();
    options.insert("language", Value::str(&row.langcode));
    let url = rupal_routing::Url::from_route("entity.taxonomy_term.canonical", params, options);
    let mut out = PhpArray::new();
    out.insert("#type", Value::str("link"));
    out.insert("#title", Value::str(&row.name));
    out.insert("#url", rupal_theme::values::url_value(&url));
    Some(out)
}

/// The field outputs of the rows (`NodeRow` stand-ins carry the ID).
pub fn row_outputs(
    _ctx: &PageContext,
    view: &ViewExecutable,
    rows: &[TermRow],
) -> Vec<(NodeRow, Vec<(String, PhpArray)>)> {
    rows.iter()
        .map(|row| {
            let outputs = view
                .fields
                .iter()
                .filter_map(|f| {
                    let o = field_output(view, &f.item.id, row)?;
                    Some((f.item.id.clone(), field_theme(view, &f.item.id, o, None)))
                })
                .collect();
            let stand_in = NodeRow {
                nid: row.id,
                title: row.name.clone(),
                langcode: row.langcode.clone(),
                ..NodeRow::default()
            };
            (stand_in, outputs)
        })
        .collect()
}
