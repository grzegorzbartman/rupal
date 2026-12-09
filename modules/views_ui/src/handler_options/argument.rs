//! `ArgumentPluginBase::buildOptionsForm()` (+ `NumericArgument`) from the
//! declared template `OPTIONS_FORMS` (`src/data/options_forms.rs`) (`handlers.argument.<plugin>`),
//! with the sub-forms of the selected default argument, validator and
//! summary style plugins (`plugins.<type>.<id>`) on their stored options,
//! the token help of the display's arguments, `processContainerRadios()`,
//! `preRenderMoveArgumentOptions()` and `submitOptionsForm()`.

use rupal_form::FormState;
use rupal_form::php::{key_str, str_of, t};
use rupal_php_compat::{ArrayKey, PhpArray, Value};

use super::{Cx, Handler, PRE_RENDER_MOVE_ARGUMENT_OPTIONS, element, not_ported, truthy};
use crate::arr;
use crate::summary::handler_labels;

/// `ArgumentPluginBase::processContainerRadios` (the name in the form).
pub const PROCESS_CONTAINER_RADIOS: &str =
    "Drupal\\views\\Plugin\\views\\argument\\ArgumentPluginBase::processContainerRadios";

/// The options forms (`src/data/options_forms.rs`) with the argument
/// plugins derived from `node_nid`'s form ([`VARIANTS`]).
pub(crate) fn forms() -> &'static crate::form_tpl::Templates {
    static FORMS: std::sync::OnceLock<crate::form_tpl::Templates> = std::sync::OnceLock::new();
    FORMS.get_or_init(|| {
        let mut docs = crate::data::options_forms::OPTIONS_FORMS.to_array();
        add_variants(&mut docs);
        crate::form_tpl::Templates::from_array(docs)
    })
}

/// The class of `node_nid` (`Drupal\node\Plugin\views\argument\Nid`) in
/// the callbacks of its dumped form.
const NID_CLASS: &str = "Drupal\\node\\Plugin\\views\\argument\\Nid";

/// The options after `validate` of an argument form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tail {
    /// `break_phrase` and `not` (`NumericArgument`).
    Numeric,
    /// None (the `Formula` date arguments).
    None,
    /// `glossary`, `limit`, `case`, `path_case`, `transform_dash`,
    /// `break_phrase` (`StringArgument`).
    String,
    /// `break_phrase`, `add_table`, `require_value`, `reduce_duplicates`
    /// (`ManyToOne` and `ManyToOneHelper`).
    ManyToOne,
}

/// The argument plugins whose form is
/// `node_nid`'s with their class in the callbacks, their "Sort by" label
/// of the summary and their options after `validate`
/// (`tests/fixtures/argument_variants.json`: PHP's differences).
const VARIANTS: &[(&str, &str, Option<&str>, Tail)] = &[
    (
        "date",
        "Drupal\\views\\Plugin\\views\\argument\\Date",
        Some("Date"),
        Tail::None,
    ),
    (
        "date_fulldate",
        "Drupal\\views\\Plugin\\views\\argument\\FullDate",
        Some("Date"),
        Tail::None,
    ),
    (
        "date_year_month",
        "Drupal\\views\\Plugin\\views\\argument\\YearMonthDate",
        Some("Date"),
        Tail::None,
    ),
    (
        "date_year",
        "Drupal\\views\\Plugin\\views\\argument\\YearDate",
        Some("Date"),
        Tail::None,
    ),
    (
        "date_month",
        "Drupal\\views\\Plugin\\views\\argument\\MonthDate",
        Some("Date"),
        Tail::None,
    ),
    (
        "date_day",
        "Drupal\\views\\Plugin\\views\\argument\\DayDate",
        Some("Date"),
        Tail::None,
    ),
    (
        "date_week",
        "Drupal\\views\\Plugin\\views\\argument\\WeekDate",
        Some("Date"),
        Tail::None,
    ),
    (
        "node_type",
        "Drupal\\node\\Plugin\\views\\argument\\Type",
        Some("Alphabetical"),
        Tail::String,
    ),
    (
        "string",
        "Drupal\\views\\Plugin\\views\\argument\\StringArgument",
        Some("Alphabetical"),
        Tail::String,
    ),
    (
        "entity_target_id",
        "Drupal\\views\\Plugin\\views\\argument\\EntityReferenceArgument",
        None,
        Tail::Numeric,
    ),
    (
        "taxonomy_index_tid",
        "Drupal\\taxonomy\\Plugin\\views\\argument\\IndexTid",
        Some("Default sort"),
        Tail::ManyToOne,
    ),
    (
        "many_to_one",
        "Drupal\\views\\Plugin\\views\\argument\\ManyToOne",
        Some("Default sort"),
        Tail::ManyToOne,
    ),
];

/// Every string with `from` gets `to` instead (the class in callbacks).
fn replace_class(v: &mut Value, from: &str, to: &str) {
    match v {
        Value::Array(a) => {
            for (_, c) in a.iter_mut() {
                replace_class(c, from, to);
            }
        }
        Value::String(_) => {
            let text = rupal_form::php::to_str(v);
            if text.contains(from) {
                *v = Value::str(&text.replace(from, to));
            }
        }
        _ => {}
    }
}

/// `handlers.argument.<plugin>` of [`VARIANTS`] from `node_nid`'s entry.
fn add_variants(docs: &mut PhpArray) {
    let Some(Value::Array(base)) =
        crate::form_tpl::lookup(docs, "handlers.argument.node_nid").cloned()
    else {
        return;
    };
    let tail_of = |entry: &PhpArray, key: &str| -> Option<Value> {
        match entry.get("form") {
            Some(Value::Array(f)) => f.get(key).cloned(),
            _ => None,
        }
    };
    let break_phrase = tail_of(&base, "break_phrase");
    let string_tail = crate::data::options_forms::STRING_ARGUMENT_TAIL.to_array();
    let many_to_one_tail = crate::data::options_forms::MANY_TO_ONE_ARGUMENT_TAIL.to_array();
    let mut variants = Vec::new();
    for (plugin, class, records, tail) in VARIANTS {
        let mut entry = Value::Array(base.clone());
        replace_class(&mut entry, NID_CLASS, class);
        let Value::Array(mut entry) = entry else {
            continue;
        };
        for part in ["form", "defaults"] {
            let section = rupal_form::php::arr_mut(&mut entry, part);
            match tail {
                Tail::Numeric => {}
                Tail::None => {
                    section.remove("break_phrase");
                    section.remove("not");
                }
                Tail::ManyToOne => {
                    section.remove("not");
                    if part == "form" {
                        for (k, v) in many_to_one_tail.iter() {
                            section.insert(k.clone(), v.clone());
                        }
                    } else {
                        for k in ["add_table", "require_value", "reduce_duplicates"] {
                            section.insert(k, Value::Bool(false));
                        }
                    }
                }
                Tail::String => {
                    section.remove("break_phrase");
                    section.remove("not");
                    if part == "form" {
                        for (k, v) in string_tail.iter() {
                            section.insert(k.clone(), v.clone());
                        }
                        if let Some(b) = &break_phrase {
                            section.insert("break_phrase", b.clone());
                        }
                    } else {
                        for (k, v) in [
                            ("glossary", Value::Bool(false)),
                            ("limit", Value::Int(0)),
                            ("case", Value::str("none")),
                            ("path_case", Value::str("none")),
                            ("transform_dash", Value::Bool(false)),
                            ("break_phrase", Value::Bool(false)),
                        ] {
                            section.insert(k, v);
                        }
                    }
                }
            }
        }
        if let Some(label) = records
            && let Some(Value::Array(form)) = entry.get_mut("form")
            && let Some(Value::Array(summary)) = form.get_mut("summary")
            && let Some(Value::Array(records)) = summary.get_mut("number_of_records")
            && let Some(Value::Array(options)) = records.get_mut("#options")
            && let Some(Value::Array(first)) = options.get_mut(0)
        {
            first.insert("$t", Value::str(label));
        }
        variants.push((*plugin, entry));
    }
    if let Some(Value::Array(handlers)) = docs.get_mut("handlers")
        && let Some(Value::Array(arguments)) = handlers.get_mut("argument")
    {
        for (plugin, entry) in variants {
            if !arguments.contains_key(plugin) {
                arguments.insert(plugin, Value::Array(entry));
            }
        }
    }
}

/// The options form entry (`defaults`, `form` template) of an argument
/// plugin, dumped or derived ([`forms`]).
#[must_use]
pub fn form_entry(plugin: &str) -> Option<PhpArray> {
    match forms().raw(&["handlers", "argument", plugin]) {
        Some(Value::Array(a)) => Some(a.clone()),
        _ => None,
    }
}

/// `encodeValidatorId()`.
fn encode_validator_id(id: &str) -> String {
    id.replace(':', "---")
}

/// `decodeValidatorId()`.
fn decode_validator_id(id: &str) -> String {
    id.replace("---", ":")
}

/// The option defaults of a plugin with `stored` on top.
fn plugin_options(plugin_type: &str, id: &str, stored: Option<&Value>) -> PhpArray {
    let mut options = match forms().raw(&["plugins", plugin_type, id, "defaults"]) {
        Some(Value::Array(d)) => d.clone(),
        _ => PhpArray::new(),
    };
    if let Some(Value::Array(stored)) = stored {
        let definition = options.clone();
        super::unpack_options(&mut options, stored, &definition, true);
    }
    options
}

/// Replaces the children of the plugin item `item` with the plugin's form
/// on its options.
fn plugin_form(item: &mut PhpArray, plugin_type: &str, id: &str, stored: Option<&Value>) {
    if forms().raw(&["plugins", plugin_type, id]).is_none() {
        return;
    }
    let vars = arr(&[("opt", Value::Array(plugin_options(plugin_type, id, stored)))]);
    let built = forms().build_path(&["plugins", plugin_type, id, "form"], &vars);
    let children: Vec<ArrayKey> = item
        .iter()
        .map(|(k, _)| k.clone())
        .filter(|k| !key_str(k).starts_with('#'))
        .collect();
    for k in children {
        item.remove(k);
    }
    crate::form_tpl::merge(item, built);
}

/// `getTokenHelp()`: the tokens of the display's arguments.
fn token_help(cx: &Cx<'_>) -> Value {
    let mut items = PhpArray::new();
    for (key, item) in cx.display.handlers("argument").iter() {
        let Value::Array(item) = item else { continue };
        let arg = key_str(key);
        let label = handler_labels(cx.display, "argument", item, false).label;
        for (token, text) in [
            (format!("{{{{ arguments.{arg} }}}}"), "@argument title"),
            (format!("{{{{ raw_arguments.{arg} }}}}"), "@argument input"),
        ] {
            let text = rupal_form::php::to_str(&t(text, &[("@argument", Value::str(&label))]));
            items.push(Value::str(&format!("{token} == {text}")));
        }
    }
    let mut out = PhpArray::new();
    if !items.is_empty() {
        out.push(element(&[(
            "#markup",
            Value::str(&format!(
                "<p>{}</p>",
                rupal_form::php::to_str(&t(
                    "The following replacement tokens are available for this argument.",
                    &[]
                ))
            )),
        )]));
        out.push(element(&[
            ("#theme", Value::str("item_list")),
            ("#items", Value::Array(items)),
        ]));
    }
    Value::Array(out)
}

/// `buildOptionsForm()` of an argument handler.
///
/// # Errors
///
/// A plugin without a generated form.
pub fn build(
    h: &Handler,
    form: &mut PhpArray,
    _state: &mut FormState,
    cx: &Cx<'_>,
) -> rupal_form::Result<()> {
    if forms().raw(&["handlers", "argument", &h.plugin]).is_none() {
        return Err(not_ported(&format!("argument plugin {}", h.plugin)));
    }
    let mut opt = h.options.clone();
    let validate_type = h.opt_str("validate.type");
    rupal_form::php::arr_mut(&mut opt, "validate")
        .insert("type", Value::str(&encode_validator_id(&validate_type)));
    let vars = arr(&[("opt", Value::Array(opt))]);
    let mut part = forms().build_path(&["handlers", "argument", &h.plugin, "form"], &vars);
    // HandlerBase's part is built by handler_base_form().
    for key in ["#pre_render", "fieldsets", "admin_label", "more"] {
        part.remove(key);
    }
    rupal_form::php::arr_mut(form, "#pre_render")
        .push(Value::str(PRE_RENDER_MOVE_ARGUMENT_OPTIONS));
    if let Some(Value::Array(radios)) = part.get_mut("default_action") {
        radios.insert(
            "#process",
            Value::Array({
                let mut l = PhpArray::new();
                l.push(Value::str(PROCESS_CONTAINER_RADIOS));
                l
            }),
        );
        // defaultActions(): "Show "Page not found"" needs a path.
        if !cx.display.has_path()
            && let Some(Value::Array(options)) = radios.get_mut("#options")
        {
            options.insert("not found", t("Hide view", &[]));
        }
    }
    if let Some(Value::Array(help)) = part.get_mut("token_help") {
        help.insert("#value", token_help(cx));
    }
    // The selected plugins on their stored options.
    let default_type = h.opt_str("default_argument_type");
    if let Some(Value::Array(item)) = part.get_mut("argument_default").and_then(|a| match a {
        Value::Array(a) => a.get_mut(default_type.as_str()),
        _ => None,
    }) {
        plugin_form(
            item,
            "argument_default",
            &default_type,
            h.opt("default_argument_options"),
        );
    }
    let encoded = encode_validator_id(&validate_type);
    if let Some(Value::Array(validate)) = part.get_mut("validate")
        && let Some(Value::Array(options)) = validate.get_mut("options")
        && let Some(Value::Array(item)) = options.get_mut(encoded.as_str())
    {
        plugin_form(
            item,
            "argument_validator",
            &validate_type,
            h.opt("validate_options"),
        );
    }
    let format = h.opt_str("summary.format");
    if let Some(Value::Array(summary)) = part.get_mut("summary")
        && let Some(Value::Array(options)) = summary.get_mut("options")
        && let Some(Value::Array(item)) = options.get_mut(format.as_str())
    {
        plugin_form(item, "style", &format, h.opt("summary_options"));
    }
    crate::form_tpl::merge(form, part);
    Ok(())
}

/// `validateOptionsForm()`: the plugins Rupal builds have no validation.
pub fn validate(_h: &Handler, _form: &PhpArray, _state: &mut FormState) {}

/// The submitted values at `options[a][b]`.
fn value_at<'a>(options: &'a PhpArray, path: &[&str]) -> Option<&'a Value> {
    let (first, rest) = path.split_first()?;
    let mut cur = options.get(*first)?;
    for p in rest {
        cur = match cur {
            Value::Array(a) => a.get(*p)?,
            _ => return None,
        };
    }
    Some(cur)
}

/// `argument_validator` `Entity::submitOptionsForm()`: the unused bundles
/// are not stored (`[]` without bundles).
fn filter_bundles(id: &str, options: &mut Value) {
    if !id.starts_with("entity:") {
        return;
    }
    let Value::Array(o) = options else {
        return;
    };
    let mut kept = PhpArray::new();
    if let Some(Value::Array(bundles)) = o.get("bundles") {
        for (k, v) in bundles.iter() {
            if rupal_typed_data::php::to_bool(v) {
                kept.insert(k.clone(), v.clone());
            }
        }
    }
    o.insert("bundles", Value::Array(kept));
}

/// `ArgumentPluginBase::submitOptionsForm()`.
pub fn submit(_h: &Handler, state: &mut FormState) {
    let Some(Value::Array(mut values)) = state.get_value("options").cloned() else {
        return;
    };
    if values.is_empty() {
        return;
    }
    let default_id = str_of(&values, "default_argument_type");
    if let Some(v) = value_at(&values, &["argument_default", &default_id]).cloned() {
        values.insert("default_argument_options", v);
    } else if forms()
        .raw(&["plugins", "argument_default", &default_id])
        .is_some()
    {
        values.insert("default_argument_options", Value::Array(PhpArray::new()));
    }
    let summary_id = value_at(&values, &["summary", "format"])
        .map(rupal_form::php::to_str)
        .unwrap_or_default();
    if let Some(v) = value_at(&values, &["summary", "options", &summary_id]).cloned() {
        values.insert("summary_options", v);
    } else if forms().raw(&["plugins", "style", &summary_id]).is_some() {
        values.insert("summary_options", Value::Array(PhpArray::new()));
    }
    if !truthy(values.get("specify_validation")) {
        let validate = rupal_form::php::arr_mut(&mut values, "validate");
        validate.insert("type", Value::str("none"));
        validate.insert(
            "options",
            Value::Array(arr(&[("none", Value::Array(PhpArray::new()))])),
        );
        validate.insert("fail", Value::str("not found"));
    }
    let sanitized = value_at(&values, &["validate", "type"])
        .map(rupal_form::php::to_str)
        .unwrap_or_default();
    let validate_id = decode_validator_id(&sanitized);
    rupal_form::php::arr_mut(&mut values, "validate").insert("type", Value::str(&validate_id));
    let known = validate_id == "none"
        || forms()
            .raw(&["plugins", "argument_validator", &validate_id])
            .is_some();
    if known {
        let mut v = value_at(&values, &["validate", "options", &sanitized])
            .cloned()
            .unwrap_or(Value::Array(PhpArray::new()));
        filter_bundles(&validate_id, &mut v);
        if let Some(Value::Array(validate)) = values.get_mut("validate")
            && let Some(Value::Array(options)) = validate.get_mut("options")
        {
            options.insert(sanitized.as_str(), v.clone());
        }
        values.insert("validate_options", v);
    }
    if !truthy(values.get("title_enable")) {
        values.insert("title", Value::str(""));
    }
    state.set_value("options", Value::Array(values));
}

/// `ArgumentPluginBase::processContainerRadios()`.
pub fn process_container_radios(
    mut el: PhpArray,
    build: &mut rupal_form::BuildContext,
) -> PhpArray {
    let Some(Value::Array(options)) = el.get("#options").cloned() else {
        return el;
    };
    let parents = match el.get("#parents") {
        Some(Value::Array(p)) => p.clone(),
        _ => PhpArray::new(),
    };
    let parent_names: Vec<String> = parents
        .iter()
        .map(|(_, v)| rupal_form::php::to_str(v))
        .collect();
    for (key, choice) in options.iter() {
        let name = key_str(key);
        let id_base = format!("edit-{}-{name}", parent_names.join("-"));
        let id = build.ids.get_unique_id(&id_base);
        let mut radio = match el.get(key.clone()) {
            Some(Value::Array(r)) => r.clone(),
            _ => PhpArray::new(),
        };
        let defaults = [
            ("#type", Value::str("radio")),
            ("#title", choice.clone()),
            ("#return_value", rupal_form::php::key_value(key)),
            (
                "#default_value",
                el.get("#default_value").cloned().unwrap_or(Value::Null),
            ),
            (
                "#attributes",
                el.get("#attributes")
                    .cloned()
                    .unwrap_or(Value::Array(PhpArray::new())),
            ),
            ("#parents", Value::Array(parents.clone())),
            ("#id", Value::str(&id)),
            ("#ajax", el.get("#ajax").cloned().unwrap_or(Value::Null)),
        ];
        for (k, v) in defaults {
            if !radio.contains_key(k) {
                radio.insert(k, v);
            }
        }
        el.insert(key.clone(), Value::Array(radio));
        let mut class = PhpArray::new();
        class.push(Value::str("views-admin-dependent"));
        el.insert(
            format!("{name}_options").as_str(),
            element(&[
                ("#type", Value::str("container")),
                (
                    "#attributes",
                    Value::Array(arr(&[("class", Value::Array(class))])),
                ),
            ]),
        );
    }
    el
}

/// `ArgumentPluginBase::preRenderMoveArgumentOptions()`.
#[must_use]
pub fn pre_render_move_argument_options(mut form: PhpArray) -> PhpArray {
    let keys: Vec<ArrayKey> = form
        .iter()
        .map(|(k, _)| k.clone())
        .filter(|k| !key_str(k).starts_with('#'))
        .collect();
    for key in keys {
        let Some(Value::Array(el)) = form.get(key.clone()).cloned() else {
            continue;
        };
        let option = el.get("#argument_option").cloned();
        if !option.as_ref().is_some_and(rupal_typed_data::php::to_bool) {
            continue;
        }
        let container = format!(
            "{}_options",
            option
                .map(|o| rupal_form::php::to_str(&o))
                .unwrap_or_default()
        );
        if let Some(Value::Array(no_argument)) = form.get_mut("no_argument")
            && let Some(Value::Array(action)) = no_argument.get_mut("default_action")
            && let Some(Value::Array(target)) = action.get_mut(container.as_str())
        {
            target.insert(key.clone(), Value::Array(el));
        }
        form.remove(key);
    }
    form
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn generated_forms_parse() {
        assert!(
            forms()
                .raw(&["handlers", "argument", "node_nid", "form"])
                .is_some()
        );
        assert!(
            forms()
                .raw(&["plugins", "argument_validator", "entity:node", "defaults"])
                .is_some()
        );
        assert_eq!(encode_validator_id("entity:node"), "entity---node");
        assert_eq!(decode_validator_id("entity---node"), "entity:node");
    }
}
