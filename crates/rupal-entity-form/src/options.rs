//! The data and callbacks of the options widgets (`options_select`,
//! `options_buttons`): the settable
//! options of a field (`getOptionsProvider()->getSettableOptions()`) and
//! `OptionsWidgetBase::validateElement()`.

use rupal_database::{Connection, Value as DbValue};
use rupal_field::definitions::FieldDefinition;
use rupal_field::widget::{FormDisplay, OPTIONS_BUTTONS_CLASS, OPTIONS_SELECT_CLASS};
use rupal_form::php;
use rupal_page::{PageContext, PageError};
use rupal_php_compat::{ArrayKey, PhpArray, Value};

/// The widget plugins whose options [`widget_options`] reads.
pub const OPTIONS_WIDGETS: &[&str] = &["options_select", "options_buttons"];

fn setup(e: impl std::fmt::Display) -> PageError {
    PageError::Setup(e.to_string())
}

/// `getSettableOptions($account)` of each field of `display` that has an
/// options widget (the value of `WidgetEnv::options`): allowed values of
/// list fields, the labels of boolean fields, and the terms of an entity
/// reference to taxonomy terms (`TermSelection`), in the content language
/// `langcode`.
///
/// # Errors
///
/// `NotImplemented` for an options provider that Rupal does not have (an
/// `allowed_values_function`, an entity reference to another entity type or
/// with another selection handler); database errors.
pub async fn widget_options(
    conn: &Connection,
    ctx: &PageContext,
    display: &FormDisplay,
    fields: &[FieldDefinition],
    langcode: &str,
) -> Result<Vec<(String, PhpArray)>, PageError> {
    let mut out = Vec::new();
    for c in &display.components {
        if !OPTIONS_WIDGETS.contains(&c.widget.as_str()) {
            continue;
        }
        let Some(field) = fields.iter().find(|f| f.name == c.name) else {
            continue;
        };
        let options = match field.field_type.as_str() {
            "list_string" | "list_integer" | "list_float" => allowed_values(field)?,
            "boolean" => {
                let mut o = PhpArray::new();
                for (k, key) in [(0, "off_label"), (1, "on_label")] {
                    o.insert(k, field.settings.get(key).cloned().unwrap_or(Value::Null));
                }
                o
            }
            "entity_reference" => term_options(conn, ctx, field, langcode).await?,
            other => {
                return Err(PageError::NotImplemented(format!(
                    "options of {other} field {}",
                    field.name
                )));
            }
        };
        out.push((field.name.clone(), options));
    }
    Ok(out)
}

/// `OptionsAllowedValues::getAllowedValues()` without a function: the
/// storage's `allowed_values` (`value => label`; config keeps a list of
/// `value`/`label` maps).
fn allowed_values(field: &FieldDefinition) -> Result<PhpArray, PageError> {
    if field
        .settings
        .get("allowed_values_function")
        .is_some_and(|f| !rupal_render::markup::php_empty(f))
    {
        return Err(PageError::NotImplemented(format!(
            "allowed_values_function of {}",
            field.name
        )));
    }
    let mut out = PhpArray::new();
    if let Some(Value::Array(allowed)) = field.settings.get("allowed_values") {
        for (k, v) in allowed.iter() {
            match v {
                Value::Array(pair) if pair.contains_key("value") => {
                    let value = pair.get("value").cloned().unwrap_or(Value::Null);
                    let key = ArrayKey::php(php::to_str(&value).as_bytes());
                    out.insert(key, pair.get("label").cloned().unwrap_or(Value::Null));
                }
                label => {
                    out.insert(k.clone(), label.clone());
                }
            }
        }
    }
    Ok(out)
}

/// `EntityReferenceItem::getSettableOptions()` with `TermSelection`:
/// `getReferenceableEntities()` (each target vocabulary's `loadTree()`, a
/// `-` per depth, the escaped label in the content language; unpublished
/// terms and their children hidden without "administer taxonomy"), keyed
/// by the vocabulary label when there is more than one vocabulary.
async fn term_options(
    conn: &Connection,
    ctx: &PageContext,
    field: &FieldDefinition,
    langcode: &str,
) -> Result<PhpArray, PageError> {
    let target = field
        .settings
        .get("target_type")
        .map(php::to_str)
        .unwrap_or_default();
    let handler = field
        .settings
        .get("handler")
        .map(php::to_str)
        .unwrap_or_default();
    if target != "taxonomy_term" || !matches!(handler.as_str(), "default" | "default:taxonomy_term")
    {
        return Err(PageError::NotImplemented(format!(
            "options of the {target} reference field {} (selection {handler})",
            field.name
        )));
    }
    let handler_settings = match field.settings.get("handler_settings") {
        Some(Value::Array(h)) => h.clone(),
        _ => PhpArray::new(),
    };
    let mut bundles: Vec<String> = match handler_settings.get("target_bundles") {
        Some(Value::Array(b)) if !b.is_empty() => b.iter().map(|(_, v)| php::to_str(v)).collect(),
        _ => Vec::new(),
    };
    let storage = rupal_config::DatabaseStorage::without_caches(conn);
    if bundles.is_empty() {
        // `array_keys($bundles)`: every vocabulary.
        bundles = storage
            .list_all("", "taxonomy.vocabulary.")
            .await
            .map_err(setup)?
            .iter()
            .filter_map(|n| n.strip_prefix("taxonomy.vocabulary."))
            .map(str::to_owned)
            .collect();
    }
    let admin = ctx.account.has_permission("administer taxonomy");
    let mut by_bundle: Vec<(String, PhpArray)> = Vec::new();
    for vid in &bundles {
        // Vocabulary::load(): a missing vocabulary is skipped.
        let Some(Value::Array(vocabulary)) = storage
            .read("", &format!("taxonomy.vocabulary.{vid}"))
            .await
            .map_err(setup)?
        else {
            continue;
        };
        let label = vocabulary.get("name").map(php::to_str).unwrap_or_default();
        let tree = rupal_entity::term_tree::TreeData::load(conn, vid)
            .await
            .map_err(setup)?
            .tree(0, None);
        if tree.is_empty() {
            continue;
        }
        let names = translated_names(conn, vid, langcode).await?;
        let mut unpublished: Vec<i64> = Vec::new();
        let mut options = PhpArray::new();
        for term in tree {
            let parent = term.parents.first().copied().unwrap_or(0);
            if !admin && (!term.status || unpublished.contains(&parent)) {
                unpublished.push(term.tid);
                continue;
            }
            let name = names
                .iter()
                .find(|(tid, _)| *tid == term.tid)
                .map_or(term.name.as_str(), |(_, n)| n.as_str());
            options.insert(
                term.tid,
                Value::str(&format!(
                    "{}{}",
                    "-".repeat(term.depth),
                    rupal_component::html::escape(name)
                )),
            );
        }
        by_bundle.push((label, options));
    }
    // One vocabulary: its options; several: optgroups by label.
    Ok(match by_bundle.len() {
        1 => by_bundle.pop().map(|(_, o)| o).unwrap_or_default(),
        _ => {
            let mut out = PhpArray::new();
            for (label, options) in by_bundle {
                out.insert(label.as_str(), Value::Array(options));
            }
            out
        }
    })
}

/// `getTranslationFromContext()`: the names of the terms of a vocabulary
/// that have a translation in `langcode`.
async fn translated_names(
    conn: &Connection,
    vid: &str,
    langcode: &str,
) -> Result<Vec<(i64, String)>, PageError> {
    let rows = conn
        .fetch_all(
            "SELECT [tid], [name] FROM {taxonomy_term_field_data} WHERE [vid] = :vid AND [langcode] = :lc",
            &rupal_database::args![":vid" => vid.to_owned(), ":lc" => langcode.to_owned()],
        )
        .await
        .map_err(setup)?;
    Ok(rows
        .iter()
        .map(|r| {
            (
                r.get("tid").and_then(DbValue::as_i64).unwrap_or(0),
                r.get("name")
                    .and_then(DbValue::to_php_string)
                    .unwrap_or_default(),
            )
        })
        .collect())
}

/// Registers `OptionsWidgetBase::validateElement()` under the callback
/// names of both widget classes (`[static::class, 'validateElement']`):
/// the required error of `_none`, and the element value as items.
pub fn register_options_widget_validate(callbacks: &mut rupal_form::FormCallbacks) {
    for class in [OPTIONS_SELECT_CLASS, OPTIONS_BUTTONS_CLASS] {
        callbacks.element_validate(&format!("{class}::validateElement"), |el, state, _| {
            let (error, items) = rupal_field::widget::options_validate_element(el);
            if let Some(error) = error {
                state.set_error(el, error)?;
            }
            state.set_value_for_element(el, items);
            Ok(())
        });
    }
}
