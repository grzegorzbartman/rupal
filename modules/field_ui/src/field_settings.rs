//! The storage and field settings forms of the field types of the Field UI:
//! `storageSettingsForm()` and
//! `fieldSettingsForm()` of the item classes that the field edit form
//! (`FieldConfigEditForm` with the `FieldStorageConfigEditForm` subform)
//! shows, their validation (`#element_validate` callbacks) and the values
//! that the form stores.
//!
//! - decimal: precision and scale; datetime and daterange: the date type;
//!   boolean: the on/off labels; link: link type and link text;
//! - `list_string` / `list_integer` / `list_float`: the allowed values table
//!   (`ListItemBase::storageSettingsForm()`, "Add another item", "Remove",
//!   `validateAllowedValues()`, `storageSettingsToConfigData()`);
//! - `entity_reference`: the target type (`EntityReferenceItem::
//!   storageSettingsForm()`) and the selection handler settings
//!   (`DefaultSelection`, `TermSelection`, `UserSelection::
//!   buildConfigurationForm()`);
//! - file and image: upload destination, display field, directory,
//!   extensions, maximum size, description, resolutions, alt and title.
//!   The default image upload of image fields is not ported (the stored
//!   `default_image` is kept).

use rupal_form::php::{self, t as tr};
use rupal_php_compat::{PhpArray, Value};
use rupal_render::markup::php_empty;

use crate::arr;

/// What the settings forms read about the site.
#[derive(Debug, Clone, Default)]
pub struct SettingsFacts {
    /// `FieldStorageConfig::hasData()`.
    pub has_data: bool,
    /// The target type options (`getEntityTypeLabels(TRUE)`): `(group,
    /// [(entity type, label)])`.
    pub entity_types: Vec<(String, Vec<(String, String)>)>,
    /// The bundle label of the target type (`getBundleLabel()`), empty for
    /// a type without bundles.
    pub bundle_label: String,
    /// The bundles of the target type, `natsort()`ed by label.
    pub bundles: Vec<(String, String)>,
    /// The "Sort by" options of each bundle of the target type (the type
    /// itself without bundles): `(bundle, [(field[.column], label)])`.
    pub sort_fields: Vec<(String, Vec<(String, String)>)>,
    /// The user roles without anonymous and authenticated.
    pub roles: Vec<(String, String)>,
    /// `views` is enabled (the "Views: Filter by an entity reference view"
    /// handler).
    pub views: bool,
    /// The writable stream wrappers (`getNames(WRITE_VISIBLE)`).
    pub schemes: Vec<(String, String)>,
    /// `Environment::getUploadMaxSize()` as `ByteSizeMarkup`.
    pub upload_max: String,
    /// The allowed values of a list field that content uses (their key and
    /// Remove are disabled; removing one is refused on save).
    pub in_use: Vec<String>,
}

/// The field types with a storage settings form.
#[must_use]
pub fn is_list(type_id: &str) -> bool {
    matches!(type_id, "list_string" | "list_integer" | "list_float")
}

fn el(pairs: &[(&str, Value)]) -> Value {
    Value::Array(arr(pairs))
}

fn options(items: &[(String, String)]) -> Value {
    let mut o = PhpArray::new();
    for (k, v) in items {
        o.insert(k.as_str(), Value::str(v));
    }
    Value::Array(o)
}

fn setting(settings: &PhpArray, key: &str) -> Value {
    settings.get(key).cloned().unwrap_or(Value::Null)
}

/// `FieldFilteredMarkup::displayAllowedTags()`.
const ALLOWED_TAGS: &str = "&lt;a&gt; &lt;b&gt; &lt;big&gt; &lt;code&gt; &lt;del&gt; &lt;em&gt; &lt;i&gt; &lt;ins&gt; &lt;pre&gt; &lt;q&gt; &lt;small&gt; &lt;span&gt; &lt;strong&gt; &lt;sub&gt; &lt;sup&gt; &lt;tt&gt; &lt;ol&gt; &lt;ul&gt; &lt;li&gt; &lt;p&gt; &lt;br&gt; &lt;img&gt;";

/// The allowed values of a list field as `(key, label)` in config order
/// (`storageSettingsFromConfigData()`).
#[must_use]
pub fn allowed_values(storage_settings: &PhpArray) -> Vec<(String, String)> {
    match storage_settings.get("allowed_values") {
        Some(Value::Array(list)) => list
            .iter()
            .filter_map(|(k, v)| match v {
                Value::Array(pair) if pair.contains_key("value") => {
                    Some((php::str_of(pair, "value"), php::str_of(pair, "label")))
                }
                Value::Array(_) => None,
                label => Some((php::key_str(k), php::to_str(label))),
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// The form state keys of the allowed values table.
pub const ALLOWED_VALUES_KEY: &str = "allowed_values";
/// See [`ALLOWED_VALUES_KEY`].
pub const ITEMS_COUNT_KEY: &str = "items_count";

/// `ListItemBase::storageSettingsForm()` (+ the list_string machine name
/// keys, the list_integer/list_float number keys): `allowed` and
/// `items_count` from the form state.
#[must_use]
#[allow(clippy::too_many_lines)]
pub fn allowed_values_form(
    type_id: &str,
    allowed: &[(String, String)],
    items_count: usize,
    in_use: &[String],
) -> PhpArray {
    let description = if type_id == "list_string" {
        format!(
            "<p>{}<br/>{}</p><p>{}</p>",
            php::to_str(&tr(
                "The name will be used in displayed options and edit forms.",
                &[]
            )),
            php::to_str(&tr(
                "The value is automatically generated machine name of the name provided and will be the stored value.",
                &[]
            )),
            php::to_str(&tr(
                "Allowed HTML tags in labels: @tags",
                &[("@tags", rupal_render::markup::markup_value(ALLOWED_TAGS))]
            ))
        )
    } else {
        let numeric = if type_id == "list_integer" {
            "The name will be used in displayed options and edit forms. The value is the stored value, and must be numeric."
        } else {
            "The name will be used in displayed options and edit forms. The value is the stored value, and must be a number."
        };
        format!(
            "<p>{}</p><p>{}</p>",
            php::to_str(&tr(numeric, &[])),
            php::to_str(&tr(
                "Allowed HTML tags in labels: @tags",
                &[("@tags", rupal_render::markup::markup_value(ALLOWED_TAGS))]
            ))
        )
    };
    let mut header = PhpArray::new();
    header.push(tr("Allowed values", &[]));
    header.push(tr("Delete", &[]));
    header.push(tr("Weight", &[]));
    let mut drag = PhpArray::new();
    drag.push(el(&[
        ("action", Value::str("order")),
        ("relationship", Value::str("sibling")),
        ("group", Value::str("weight")),
    ]));
    let mut table = arr(&[
        ("#type", Value::str("table")),
        ("#header", Value::Array(header)),
        (
            "#attributes",
            el(&[
                ("id", Value::str("allowed-values-order")),
                ("data-field-list-table", Value::Bool(true)),
                ("class", php::list(&["allowed-values-table"])),
            ]),
        ),
        ("#tabledrag", Value::Array(drag)),
    ]);
    for delta in 0..=items_count {
        let (key, label) = allowed.get(delta).cloned().unwrap_or_default();
        let mut key_el = arr(&[
            (
                "#type",
                Value::str(match type_id {
                    "list_string" => "machine_name",
                    _ => "number",
                }),
            ),
            ("#maxlength", Value::Int(255)),
            ("#title", tr("Value", &[])),
            ("#default_value", Value::str(&key)),
            ("#weight", Value::Int(-20)),
            ("#required", Value::Bool(delta == 0)),
        ]);
        if type_id == "list_string" {
            // ListStringItem: the machine name of the label, any value
            // accepted (no #element_validate), never "exists".
            let mut source = PhpArray::new();
            for p in [
                "field_storage",
                "subform",
                "settings",
                "allowed_values",
                "table",
            ] {
                source.push(Value::str(p));
            }
            source.push(Value::Int(i64::try_from(delta).unwrap_or(0)));
            source.push(Value::str("item"));
            source.push(Value::str("label"));
            key_el.insert(
                "#machine_name",
                el(&[
                    (
                        "exists",
                        Value::str(
                            "Drupal\\options\\Plugin\\Field\\FieldType\\ListStringItem::exists",
                        ),
                    ),
                    ("source", Value::Array(source)),
                ]),
            );
            key_el.insert("#element_validate", Value::Array(PhpArray::new()));
            key_el.insert("#description", Value::str(""));
        }
        let mut delete = arr(&[
            ("#type", Value::str("submit")),
            ("#value", tr("Remove", &[])),
            ("#name", Value::str(&format!("remove_row_button__{delta}"))),
            ("#id", Value::str(&format!("remove_row_button__{delta}"))),
            ("#delta", Value::Int(i64::try_from(delta).unwrap_or(0))),
            ("#submit", php::list(&["::deleteAllowedValue"])),
            ("#limit_validation_errors", Value::Array(PhpArray::new())),
            (
                "#ajax",
                el(&[
                    ("callback", Value::str("::storageAjax")),
                    ("wrapper", Value::str("field-combined")),
                    ("effect", Value::str("fade")),
                ]),
            ),
        ]);
        // Disable the remove button if there is only one row in the table.
        if items_count == 0 {
            delete.insert("#attributes", el(&[("disabled", Value::str("disabled"))]));
        }
        if delta < allowed.len() && in_use.contains(&key) {
            key_el.insert("#attributes", el(&[("disabled", Value::str("disabled"))]));
            delete.insert("#attributes", el(&[("disabled", Value::str("disabled"))]));
            delete.insert(
                "message",
                el(&[
                    ("#type", Value::str("item")),
                    ("#markup", tr("Cannot be removed: option in use.", &[])),
                ]),
            );
        }
        let row = arr(&[
            ("#attributes", el(&[("class", php::list(&["draggable"]))])),
            ("#weight", Value::Int(i64::try_from(delta).unwrap_or(0))),
            (
                "item",
                el(&[
                    (
                        "label",
                        el(&[
                            ("#type", Value::str("textfield")),
                            ("#title", tr("Name", &[])),
                            ("#weight", Value::Int(-30)),
                            ("#default_value", Value::str(&label)),
                            ("#required", Value::Bool(delta == 0)),
                        ]),
                    ),
                    ("key", Value::Array(key_el)),
                ]),
            ),
            ("delete", Value::Array(delete)),
            (
                "weight",
                el(&[
                    ("#type", Value::str("weight")),
                    (
                        "#title",
                        tr(
                            "Weight for row @number",
                            &[("@number", Value::Int(i64::try_from(delta).unwrap_or(0) + 1))],
                        ),
                    ),
                    ("#title_display", Value::str("invisible")),
                    ("#delta", Value::Int(50)),
                    ("#default_value", Value::Int(0)),
                    ("#attributes", el(&[("class", php::list(&["weight"]))])),
                ]),
            ),
        ]);
        table.insert(i64::try_from(delta).unwrap_or(0), Value::Array(row));
    }
    table.insert(
        "#max_delta",
        Value::Int(i64::try_from(items_count).unwrap_or(0)),
    );
    let container = arr(&[
        ("#type", Value::str("container")),
        ("#required", Value::Bool(true)),
        ("#id", Value::str("allowed-values-wrapper")),
        ("help_text", el(&[("#markup", Value::str(&description))])),
        ("table", Value::Array(table)),
        (
            "add_more_allowed_values",
            el(&[
                ("#type", Value::str("submit")),
                ("#name", Value::str("add_more_allowed_values")),
                ("#value", tr("Add another item", &[])),
                (
                    "#attributes",
                    el(&[
                        ("class", php::list(&["field-add-more-submit"])),
                        ("data-field-list-button", Value::Bool(true)),
                    ]),
                ),
                ("#limit_validation_errors", Value::Array(PhpArray::new())),
                ("#submit", php::list(&["::addMoreAllowedValues"])),
                (
                    "#ajax",
                    el(&[
                        ("callback", Value::str("::storageAjax")),
                        ("wrapper", Value::str("field-combined")),
                        ("effect", Value::str("fade")),
                    ]),
                ),
            ]),
        ),
    ]);
    arr(&[
        ("allowed_values", Value::Array(container)),
        (
            "allowed_values_function",
            el(&[
                ("#type", Value::str("item")),
                ("#title", tr("Allowed values list", &[])),
                ("#access", Value::Bool(false)),
                ("#value", Value::str("")),
            ]),
        ),
    ])
}

/// `validateAllowedValue()` of a key: the error, if any.
fn invalid_key(type_id: &str, key: &str) -> Option<Value> {
    match type_id {
        "list_string" => (key.chars().count() > 255).then(|| {
            tr(
                "Allowed values list: each key must be a string at most 255 characters long.",
                &[],
            )
        }),
        "list_integer" => {
            let digits = key.strip_prefix('-').unwrap_or(key);
            (digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()))
                .then(|| tr("Allowed values list: keys must be integers.", &[]))
        }
        _ => (!is_numeric(key)).then(|| {
            tr(
                "Allowed values list: each key must be a valid integer or decimal.",
                &[],
            )
        }),
    }
}

/// PHP `is_numeric()` of a string.
fn is_numeric(s: &str) -> bool {
    let t = s.trim_start();
    !t.is_empty() && t.trim_end_matches(' ').len() == t.len() && t.parse::<f64>().is_ok() && {
        let lower = t.to_ascii_lowercase();
        !lower.contains("inf") && !lower.contains("nan") && !lower.starts_with("0x")
    }
}

/// `ListItemBase::validateAllowedValues()`: the posted rows (`key`, `label`,
/// `weight` in input order) as `(key, label)`, or the error message.
///
/// # Errors
///
/// The translated message of `setError()`.
pub fn validate_allowed_values(
    type_id: &str,
    rows: &[(String, String, i64)],
    has_data: bool,
) -> Result<Vec<(String, String)>, Value> {
    let mut items: Vec<(usize, String, i64)> = Vec::new();
    for (position, (key, label, weight)) in rows.iter().enumerate() {
        let text = match (key.is_empty(), label.is_empty()) {
            (false, false) => format!("{key}|{label}"),
            (false, true) => key.clone(),
            (true, false) => label.clone(),
            (true, true) => continue,
        };
        // array_filter(): '0' is empty in PHP.
        if text == "0" {
            continue;
        }
        items.push((position, text, *weight));
    }
    // uksort() by the submitted weights (stable for equal weights).
    items.sort_by_key(|(_, _, w)| *w);
    // extractAllowedValues().
    let mut values: Vec<(String, String)> = Vec::new();
    let (mut explicit, mut generated) = (false, false);
    for (position, text, _) in items {
        let (key, value) = if let Some((k, v)) = text.rsplit_once('|') {
            explicit = true;
            (k.trim().to_owned(), v.trim().to_owned())
        } else if invalid_key(type_id, &text).is_none() {
            explicit = true;
            (text.clone(), text)
        } else if !has_data {
            generated = true;
            (position.to_string(), text)
        } else {
            return Err(tr("Allowed values list: invalid input.", &[]));
        };
        match values.iter_mut().find(|(k, _)| *k == key) {
            Some(slot) => slot.1 = value,
            None => values.push((key, value)),
        }
    }
    if explicit && generated {
        return Err(tr("Allowed values list: invalid input.", &[]));
    }
    for (key, _) in &values {
        if let Some(e) = invalid_key(type_id, key) {
            return Err(e);
        }
    }
    Ok(values)
}

/// `storageSettingsToConfigData()`: the allowed values as a list of
/// `value`/`label` (`castAllowedValue()`).
#[must_use]
pub fn allowed_values_config(type_id: &str, values: &[(String, String)]) -> Value {
    let mut list = PhpArray::new();
    for (key, label) in values {
        let value = match type_id {
            "list_integer" => Value::Int(key.trim().parse::<i64>().unwrap_or(0)),
            "list_float" => Value::Float(key.trim().parse::<f64>().unwrap_or(0.0)),
            _ => Value::str(key),
        };
        list.push(el(&[("value", value), ("label", Value::str(label))]));
    }
    Value::Array(list)
}

/// `storageSettingsForm()` of the other field types (`settings` with the
/// defaults merged).
#[must_use]
pub fn storage_settings_form(
    type_id: &str,
    settings: &PhpArray,
    facts: &SettingsFacts,
) -> PhpArray {
    let mut out = PhpArray::new();
    let disabled = Value::Bool(facts.has_data);
    match type_id {
        "string" => {
            out.insert(
                "max_length",
                el(&[
                    ("#type", Value::str("number")),
                    ("#title", tr("Maximum length", &[])),
                    ("#default_value", setting(settings, "max_length")),
                    ("#required", Value::Bool(true)),
                    (
                        "#description",
                        tr("The maximum length of the field in characters.", &[]),
                    ),
                    ("#min", Value::Int(1)),
                    ("#disabled", disabled),
                ]),
            );
        }
        "decimal" => {
            out.insert(
                "precision",
                el(&[
                    ("#type", Value::str("number")),
                    ("#title", tr("Precision", &[])),
                    ("#min", Value::Int(10)),
                    ("#max", Value::Int(32)),
                    ("#default_value", setting(settings, "precision")),
                    (
                        "#description",
                        tr(
                            "The total number of digits to store in the database, including those to the right of the decimal.",
                            &[],
                        ),
                    ),
                    ("#disabled", disabled.clone()),
                ]),
            );
            out.insert(
                "scale",
                el(&[
                    ("#type", Value::str("number")),
                    ("#title", tr("Scale", &[])),
                    ("#min", Value::Int(0)),
                    ("#max", Value::Int(10)),
                    ("#default_value", setting(settings, "scale")),
                    (
                        "#description",
                        tr("The number of digits to the right of the decimal.", &[]),
                    ),
                    ("#disabled", disabled),
                ]),
            );
        }
        // DateRangeItem::storageSettingsForm(): the datetime form with the
        // `allday` option.
        "datetime" | "daterange" => {
            let mut types = vec![
                ("datetime", tr("Date and time", &[])),
                ("date", tr("Date only", &[])),
            ];
            if type_id == "daterange" {
                types.push(("allday", tr("All Day", &[])));
            }
            out.insert(
                "datetime_type",
                el(&[
                    ("#type", Value::str("select")),
                    ("#title", tr("Date type", &[])),
                    (
                        "#description",
                        tr("Choose the type of date to create.", &[]),
                    ),
                    ("#default_value", setting(settings, "datetime_type")),
                    ("#options", el(&types)),
                    ("#disabled", disabled),
                ]),
            );
        }
        "entity_reference" => {
            let mut groups = PhpArray::new();
            for (group, types) in &facts.entity_types {
                let mut o = PhpArray::new();
                for (id, label) in types {
                    o.insert(id.as_str(), tr(label, &[]));
                }
                groups.insert(group.as_str(), Value::Array(o));
            }
            out.insert(
                "target_type",
                el(&[
                    ("#type", Value::str("select")),
                    ("#title", tr("Type of item to reference", &[])),
                    ("#default_value", setting(settings, "target_type")),
                    ("#required", Value::Bool(true)),
                    ("#disabled", disabled),
                    ("#size", Value::Int(1)),
                    ("#options", Value::Array(groups)),
                ]),
            );
        }
        "file" | "image" => {
            if type_id == "file" {
                out.insert(
                    "display_field",
                    el(&[
                        ("#type", Value::str("checkbox")),
                        ("#title", tr("Enable <em>Display</em> field", &[])),
                        ("#default_value", setting(settings, "display_field")),
                        (
                            "#description",
                            tr(
                                "The display option allows users to choose if a file should be shown when viewing the content.",
                                &[],
                            ),
                        ),
                    ]),
                );
                out.insert(
                    "display_default",
                    el(&[
                        ("#type", Value::str("checkbox")),
                        ("#title", tr("Files displayed by default", &[])),
                        ("#default_value", setting(settings, "display_default")),
                        (
                            "#description",
                            tr(
                                "This setting only has an effect if the display option is enabled.",
                                &[],
                            ),
                        ),
                        (
                            "#states",
                            el(&[(
                                "visible",
                                el(&[(
                                    ":input[name=\"field_storage[subform][settings][display_field]\"]",
                                    el(&[("checked", Value::Bool(true))]),
                                )]),
                            )]),
                        ),
                    ]),
                );
            }
            let mut scheme = arr(&[
                ("#type", Value::str("radios")),
                ("#title", tr("Upload destination", &[])),
                ("#options", {
                    let mut o = PhpArray::new();
                    for (k, v) in &facts.schemes {
                        o.insert(k.as_str(), tr(v, &[]));
                    }
                    Value::Array(o)
                }),
                ("#default_value", setting(settings, "uri_scheme")),
                (
                    "#description",
                    tr(
                        "Select where the final files should be stored. Private file storage has significantly more overhead than public files, but allows restricted access to files within this field.",
                        &[],
                    ),
                ),
            ]);
            if type_id == "file" {
                scheme.insert("#disabled", Value::Bool(facts.has_data));
            }
            out.insert("uri_scheme", Value::Array(scheme));
        }
        _ => {}
    }
    out
}

/// The handler options of a reference field (`getSelectionGroups()`).
fn handler_options(target_type: &str, facts: &SettingsFacts) -> PhpArray {
    let mut o = PhpArray::new();
    o.insert(
        format!("default:{target_type}").as_str(),
        Value::str("Default"),
    );
    if facts.views {
        o.insert(
            "views",
            Value::str("Views: Filter by an entity reference view"),
        );
    }
    o
}

/// `DefaultSelection::buildConfigurationForm()` (+ `TermSelection`,
/// `UserSelection`).
#[allow(clippy::too_many_lines)]
fn selection_form(target_type: &str, handler: &PhpArray, facts: &SettingsFacts) -> PhpArray {
    let mut form = PhpArray::new();
    let filter = php::arr(handler, "filter");
    if target_type == "user" {
        form.insert(
            "include_anonymous",
            el(&[
                ("#type", Value::str("checkbox")),
                ("#title", tr("Include the anonymous user.", &[])),
                (
                    "#default_value",
                    handler
                        .get("include_anonymous")
                        .cloned()
                        .unwrap_or(Value::Bool(true)),
                ),
            ]),
        );
        let filter_type = filter
            .get("type")
            .map_or_else(|| "_none".to_owned(), php::to_str);
        let mut settings = arr(&[
            ("#type", Value::str("container")),
            (
                "#attributes",
                el(&[("class", php::list(&["entity_reference-settings"]))]),
            ),
        ]);
        if filter_type == "role" {
            let mut default = PhpArray::new();
            if let Some(Value::Array(r)) = filter.get("role") {
                for (k, v) in r.iter() {
                    default.insert(k.clone(), v.clone());
                }
            }
            settings.insert(
                "role",
                el(&[
                    ("#type", Value::str("checkboxes")),
                    ("#title", tr("Restrict to the selected roles", &[])),
                    ("#required", Value::Bool(true)),
                    ("#options", options(&facts.roles)),
                    ("#default_value", Value::Array(default)),
                    // formProcessMergeParent(): `filter[role]`.
                    (
                        "#parents",
                        php::list(&["settings", "handler_settings", "filter", "role"]),
                    ),
                ]),
            );
        }
        form.insert(
            "filter",
            el(&[
                (
                    "type",
                    el(&[
                        ("#type", Value::str("select")),
                        ("#title", tr("Filter by", &[])),
                        (
                            "#options",
                            el(&[
                                ("_none", tr("- None -", &[])),
                                ("role", tr("User role", &[])),
                            ]),
                        ),
                        ("#ajax", handler_ajax()),
                        ("#limit_validation_errors", Value::Array(PhpArray::new())),
                        ("#default_value", Value::str(&filter_type)),
                    ]),
                ),
                ("settings", Value::Array(settings)),
            ]),
        );
    }
    let has_bundles = !facts.bundle_label.is_empty();
    let target_bundles = match handler.get("target_bundles") {
        Some(Value::Array(a)) => a.clone(),
        _ => PhpArray::new(),
    };
    let selected: Vec<(String, String)> = facts
        .bundles
        .iter()
        .filter(|(b, _)| target_bundles.iter().any(|(_, v)| php::to_str(v) == *b))
        .cloned()
        .collect();
    if has_bundles {
        form.insert(
            "target_bundles",
            el(&[
                ("#type", Value::str("checkboxes")),
                ("#title", Value::str(&facts.bundle_label)),
                ("#options", options(&facts.bundles)),
                ("#default_value", Value::Array(target_bundles.clone())),
                ("#required", Value::Bool(true)),
                ("#size", Value::Int(6)),
                ("#multiple", Value::Bool(true)),
                ("#ajax", handler_ajax()),
                ("#limit_validation_errors", Value::Array(PhpArray::new())),
            ]),
        );
        form.insert(
            "target_bundles_update",
            el(&[
                ("#type", Value::str("submit")),
                ("#value", tr("Update form", &[])),
                ("#limit_validation_errors", Value::Array(PhpArray::new())),
                ("#attributes", el(&[("class", php::list(&["js-hide"]))])),
                ("#submit", php::list(&["::settingsAjaxSubmit"])),
            ]),
        );
    } else {
        form.insert(
            "target_bundles",
            el(&[
                ("#type", Value::str("value")),
                ("#value", Value::Array(PhpArray::new())),
            ]),
        );
    }
    let sort = php::arr(handler, "sort");
    // defaultConfiguration(): TermSelection sorts by name.
    let (default_field, default_direction) = if target_type == "taxonomy_term" {
        ("name", "asc")
    } else {
        ("_none", "ASC")
    };
    let sort_field = sort
        .get("field")
        .map_or_else(|| default_field.to_owned(), php::to_str);
    let mut sort_options = PhpArray::new();
    let bundles_of_sort: Vec<String> = if has_bundles {
        selected.iter().map(|(b, _)| b.clone()).collect()
    } else {
        vec![target_type.to_owned()]
    };
    for (bundle, fields) in &facts.sort_fields {
        if !bundles_of_sort.contains(bundle) {
            continue;
        }
        for (k, v) in fields {
            if !sort_options.contains_key(k.as_str()) {
                sort_options.insert(k.as_str(), tr("@label", &[("@label", Value::str(v))]));
            }
        }
    }
    let bundles_state = || {
        (
            ":input[name^=\"settings[handler_settings][target_bundles][\"]",
            el(&[("checked", Value::Bool(true))]),
        )
    };
    let mut field = arr(&[
        ("#type", Value::str("select")),
        ("#title", tr("Sort by", &[])),
        ("#options", Value::Array(sort_options)),
        ("#ajax", handler_ajax()),
        ("#empty_value", Value::str("_none")),
        ("#sort_options", Value::Bool(true)),
        ("#limit_validation_errors", Value::Array(PhpArray::new())),
        ("#default_value", Value::str(&sort_field)),
    ]);
    let mut direction_visible = arr(&[(
        ":input[name=\"settings[handler_settings][sort][field]\"]",
        el(&[("!value", Value::str("_none"))]),
    )]);
    if has_bundles {
        field.insert("#states", el(&[("visible", el(&[bundles_state()]))]));
        direction_visible.push(el(&[bundles_state()]));
    }
    let mut sort_el = arr(&[
        ("field", Value::Array(field)),
        (
            "settings",
            el(&[
                ("#type", Value::str("container")),
                (
                    "#attributes",
                    el(&[("class", php::list(&["entity_reference-settings"]))]),
                ),
                (
                    "direction",
                    el(&[
                        ("#type", Value::str("select")),
                        ("#title", tr("Sort direction", &[])),
                        ("#required", Value::Bool(true)),
                        (
                            "#options",
                            el(&[
                                ("ASC", tr("Ascending", &[])),
                                ("DESC", tr("Descending", &[])),
                            ]),
                        ),
                        (
                            "#default_value",
                            sort.get("direction")
                                .cloned()
                                .unwrap_or_else(|| Value::str(default_direction)),
                        ),
                        (
                            "#states",
                            el(&[("visible", Value::Array(direction_visible))]),
                        ),
                        // formProcessMergeParent(): `sort[direction]`.
                        (
                            "#parents",
                            php::list(&["settings", "handler_settings", "sort", "direction"]),
                        ),
                    ]),
                ),
            ]),
        ),
    ]);
    // TermSelection: the terms are sorted by name.
    if target_type == "taxonomy_term" {
        sort_el.insert("#access", Value::Bool(false));
    }
    form.insert("sort", Value::Array(sort_el));
    form.insert(
        "auto_create",
        el(&[
            ("#type", Value::str("checkbox")),
            (
                "#title",
                tr(
                    "Create referenced entities if they don't already exist",
                    &[],
                ),
            ),
            (
                "#default_value",
                handler
                    .get("auto_create")
                    .cloned()
                    .unwrap_or(Value::Bool(false)),
            ),
            ("#weight", Value::Int(-2)),
        ]),
    );
    if has_bundles {
        form.insert(
            "auto_create_bundle",
            el(&[
                ("#type", Value::str("select")),
                ("#title", tr("Store new items in", &[])),
                ("#options", options(&selected)),
                (
                    "#default_value",
                    handler
                        .get("auto_create_bundle")
                        .cloned()
                        .unwrap_or(Value::Null),
                ),
                ("#access", Value::Bool(selected.len() > 1)),
                (
                    "#states",
                    el(&[(
                        "visible",
                        el(&[(
                            ":input[name=\"settings[handler_settings][auto_create]\"]",
                            el(&[("checked", Value::Bool(true))]),
                        )]),
                    )]),
                ),
                ("#weight", Value::Int(-1)),
            ]),
        );
    }
    form
}

/// The `#ajax` of the handler elements (`fieldSettingsAjaxProcess()`).
fn handler_ajax() -> Value {
    el(&[
        (
            "trigger_as",
            el(&[("name", Value::str("handler_settings_submit"))]),
        ),
        ("wrapper", Value::str("field-combined")),
        ("event", Value::str("change")),
    ])
}

/// `fieldSettingsForm()` of the field types without a form in
/// `FieldEditForm` itself (the text and number settings stay there):
/// `settings` with the defaults merged, `storage` the storage settings.
#[must_use]
#[allow(clippy::too_many_lines)]
pub fn field_settings_form(
    type_id: &str,
    settings: &PhpArray,
    storage: &PhpArray,
    facts: &SettingsFacts,
) -> PhpArray {
    let mut out = PhpArray::new();
    match type_id {
        "boolean" => {
            for (key, title) in [("on_label", "\"On\" label"), ("off_label", "\"Off\" label")] {
                out.insert(
                    key,
                    el(&[
                        ("#type", Value::str("textfield")),
                        ("#title", tr(title, &[])),
                        ("#default_value", setting(settings, key)),
                        ("#required", Value::Bool(true)),
                    ]),
                );
            }
        }
        "link" => {
            out.insert(
                "link_type",
                el(&[
                    ("#type", Value::str("radios")),
                    ("#title", tr("Allowed link type", &[])),
                    ("#default_value", setting(settings, "link_type")),
                    ("#options", {
                        let mut o = PhpArray::new();
                        o.insert(1, tr("Internal links only", &[]));
                        o.insert(16, tr("External links only", &[]));
                        o.insert(17, tr("Both internal and external links", &[]));
                        Value::Array(o)
                    }),
                ]),
            );
            out.insert(
                "title",
                el(&[
                    ("#type", Value::str("radios")),
                    ("#title", tr("Allow link text", &[])),
                    ("#default_value", setting(settings, "title")),
                    ("#options", {
                        let mut o = PhpArray::new();
                        o.insert(0, tr("Disabled", &[]));
                        o.insert(1, tr("Optional", &[]));
                        o.insert(2, tr("Required", &[]));
                        Value::Array(o)
                    }),
                ]),
            );
        }
        "entity_reference" => {
            let target = php::str_of(storage, "target_type");
            let handler = php::arr(settings, "handler_settings");
            let mut handler_settings = arr(&[
                ("#type", Value::str("container")),
                (
                    "#attributes",
                    el(&[("class", php::list(&["entity_reference-settings"]))]),
                ),
            ]);
            for (k, v) in selection_form(&target, &handler, facts).iter() {
                handler_settings.insert(k.clone(), v.clone());
            }
            out.insert("#type", Value::str("container"));
            out.insert(
                "handler",
                el(&[
                    ("#type", Value::str("details")),
                    ("#title", tr("Reference type", &[])),
                    ("#open", Value::Bool(true)),
                    ("#tree", Value::Bool(true)),
                    // formProcessMergeParent(): `settings[handler]`.
                    ("#parents", php::list(&["settings"])),
                    (
                        "handler",
                        el(&[
                            ("#type", Value::str("select")),
                            ("#title", tr("Reference method", &[])),
                            ("#options", Value::Array(handler_options(&target, facts))),
                            ("#default_value", setting(settings, "handler")),
                            ("#required", Value::Bool(true)),
                            ("#ajax", handler_ajax()),
                            ("#limit_validation_errors", Value::Array(PhpArray::new())),
                        ]),
                    ),
                    (
                        "handler_submit",
                        el(&[
                            ("#type", Value::str("submit")),
                            ("#name", Value::str("handler_settings_submit")),
                            ("#value", tr("Change handler", &[])),
                            ("#limit_validation_errors", Value::Array(PhpArray::new())),
                            ("#attributes", el(&[("class", php::list(&["js-hide"]))])),
                            ("#submit", php::list(&["::settingsAjaxSubmit"])),
                        ]),
                    ),
                    ("handler_settings", Value::Array(handler_settings)),
                ]),
            );
        }
        "file" | "image" => {
            out.insert(
                "file_directory",
                el(&[
                    ("#type", Value::str("textfield")),
                    ("#title", tr("File directory", &[])),
                    ("#default_value", setting(settings, "file_directory")),
                    (
                        "#description",
                        tr(
                            "Optional subdirectory within the upload destination where files will be stored. Do not include preceding or trailing slashes.",
                            &[],
                        ),
                    ),
                    ("#weight", Value::Int(3)),
                ]),
            );
            out.insert(
                "file_extensions",
                el(&[
                    ("#type", Value::str("textfield")),
                    ("#title", tr("Allowed file extensions", &[])),
                    (
                        "#default_value",
                        Value::str(
                            &php::to_str(&setting(settings, "file_extensions")).replace(' ', ", "),
                        ),
                    ),
                    (
                        "#description",
                        tr(
                            "Separate extensions with a comma or space. Each extension can contain alphanumeric characters, '.', and '_', and should start and end with an alphanumeric character.",
                            &[],
                        ),
                    ),
                    ("#weight", Value::Int(1)),
                    ("#maxlength", Value::Int(256)),
                    ("#required", Value::Bool(true)),
                ]),
            );
            out.insert(
                "max_filesize",
                el(&[
                    ("#type", Value::str("textfield")),
                    ("#title", tr("Maximum upload size", &[])),
                    ("#default_value", setting(settings, "max_filesize")),
                    (
                        "#description",
                        tr(
                            "Enter a value like \"512\" (bytes), \"80 KB\" (kilobytes) or \"50 MB\" (megabytes) in order to restrict the allowed file size. If left empty the file sizes could be limited only by PHP's maximum post and file upload sizes (current limit <strong>%limit</strong>).",
                            &[("%limit", Value::str(&facts.upload_max))],
                        ),
                    ),
                    ("#size", Value::Int(10)),
                    ("#weight", Value::Int(5)),
                ]),
            );
            if type_id == "file" {
                out.insert(
                    "description_field",
                    el(&[
                        ("#type", Value::str("checkbox")),
                        ("#title", tr("Enable <em>Description</em> field", &[])),
                        ("#default_value", setting(settings, "description_field")),
                        (
                            "#description",
                            tr(
                                "The description field allows users to enter a description about the uploaded file.",
                                &[],
                            ),
                        ),
                        ("#weight", Value::Int(11)),
                    ]),
                );
            } else {
                image_settings(settings, &mut out);
            }
        }
        _ => {}
    }
    out
}

/// `ImageItem::fieldSettingsForm()` without the default image.
fn image_settings(settings: &PhpArray, out: &mut PhpArray) {
    for (key, title, weight, help, prefix) in [
        (
            "max_resolution",
            "Maximum image dimensions",
            4.1,
            "The maximum allowed image size expressed as WIDTH×HEIGHT (e.g. 640×480). Leave blank for no restriction. If a larger image is uploaded, it will be resized to reflect the given width and height. Resizing images on upload will cause the loss of <a href=\"http://wikipedia.org/wiki/Exchangeable_image_file_format\">EXIF data</a> in the image.",
            "Maximum",
        ),
        (
            "min_resolution",
            "Minimum image dimensions",
            4.2,
            "The minimum allowed image size expressed as WIDTH×HEIGHT (e.g. 640×480). Leave blank for no restriction. If a smaller image is uploaded, it will be rejected.",
            "Minimum",
        ),
    ] {
        let current = php::to_str(&setting(settings, key));
        let (x, y) = current.split_once('x').unwrap_or((current.as_str(), ""));
        out.insert(
            key,
            el(&[
                ("#type", Value::str("item")),
                ("#title", tr(title, &[])),
                ("#weight", Value::Float(weight)),
                ("#description", tr(help, &[])),
                (
                    "x",
                    el(&[
                        ("#type", Value::str("number")),
                        ("#title", tr(&format!("{prefix} width"), &[])),
                        ("#title_display", Value::str("invisible")),
                        ("#default_value", Value::str(x)),
                        ("#min", Value::Int(1)),
                        ("#field_suffix", Value::str(" × ")),
                        (
                            "#prefix",
                            Value::str("<div class=\"form--inline clearfix\">"),
                        ),
                    ]),
                ),
                (
                    "y",
                    el(&[
                        ("#type", Value::str("number")),
                        ("#title", tr(&format!("{prefix} height"), &[])),
                        ("#title_display", Value::str("invisible")),
                        ("#default_value", Value::str(y)),
                        ("#min", Value::Int(1)),
                        (
                            "#field_suffix",
                            Value::str(&format!(" {}", php::to_str(&tr("pixels", &[])))),
                        ),
                        ("#suffix", Value::str("</div>")),
                    ]),
                ),
            ]),
        );
    }
    for (key, title, help, weight, state) in [
        (
            "alt_field",
            "Enable <em>Alt</em> field",
            Some(
                "Short description of the image used by screen readers and displayed when the image is not loaded. Enabling this field is recommended.",
            ),
            9,
            None,
        ),
        (
            "alt_field_required",
            "<em>Alt</em> field required",
            Some("Making this field required is recommended."),
            10,
            Some("settings[alt_field]"),
        ),
        (
            "title_field",
            "Enable <em>Title</em> field",
            Some(
                "The title attribute is used as a tooltip when the mouse hovers over the image. Enabling this field is not recommended as it can cause problems with screen readers.",
            ),
            11,
            None,
        ),
        (
            "title_field_required",
            "<em>Title</em> field required",
            None,
            12,
            Some("settings[title_field]"),
        ),
    ] {
        let mut e = arr(&[
            ("#type", Value::str("checkbox")),
            ("#title", tr(title, &[])),
            ("#default_value", setting(settings, key)),
        ]);
        if let Some(h) = help {
            e.insert("#description", tr(h, &[]));
        }
        e.insert("#weight", Value::Int(weight));
        if let Some(name) = state {
            e.insert(
                "#states",
                el(&[(
                    "visible",
                    el(&[(
                        &format!(":input[name=\"{name}\"]"),
                        el(&[("checked", Value::Bool(true))]),
                    )]),
                )]),
            );
        }
        out.insert(key, Value::Array(e));
    }
}

/// `FileItem::validateExtensions()`: the normalized list or the error.
///
/// # Errors
///
/// PHP's message.
pub fn validate_extensions(value: &str, allow_insecure: bool) -> Result<String, Value> {
    let lower = value.trim().to_lowercase();
    let mut normalized = String::new();
    let mut chars = lower.chars().peekable();
    // preg_replace('/([, ]+\.?)/', ' ', ...)
    while let Some(c) = chars.next() {
        if c == ',' || c == ' ' {
            while matches!(chars.peek(), Some(',' | ' ')) {
                chars.next();
            }
            if chars.peek() == Some(&'.') {
                chars.next();
            }
            normalized.push(' ');
        } else {
            normalized.push(c);
        }
    }
    let mut list: Vec<&str> = Vec::new();
    for e in normalized.split(' ').filter(|e| !e.is_empty()) {
        if !list.contains(&e) {
            list.push(e);
        }
    }
    let joined = list.join(" ");
    let valid = !list.is_empty()
        && list.iter().all(|e| {
            let b = e.as_bytes();
            b.first().is_some_and(u8::is_ascii_alphanumeric)
                && b.last().is_some_and(u8::is_ascii_alphanumeric)
                && b.iter().all(|c| {
                    c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'.' || *c == b'_'
                })
                && !b
                    .windows(2)
                    .any(|w| matches!(w[0], b'.' | b'_') && matches!(w[1], b'.' | b'_'))
        });
    if !valid {
        return Err(tr(
            "The list of allowed extensions is not valid. Allowed characters are a-z, 0-9, '.', and '_'. The first and last characters cannot be '.' or '_', and these two characters cannot appear next to each other. Separate extensions with a comma or space.",
            &[],
        ));
    }
    if !list.contains(&"txt") && !allow_insecure {
        // FileSystemInterface::INSECURE_EXTENSION_REGEX.
        const INSECURE: &[&str] = &[
            "phar", "php", "pl", "py", "cgi", "asp", "js", "htaccess", "phtml",
        ];
        for e in &list {
            let last = e.rsplit('.').next().unwrap_or(e);
            let insecure = INSECURE.contains(&last)
                || (last.starts_with("php") && last[3..].chars().all(|c| c.is_ascii_digit()));
            if insecure {
                return Err(tr(
                    "Add %txt_extension to the list of allowed extensions to securely upload files with a %extension extension. The %txt_extension extension will then be added automatically.",
                    &[
                        ("%extension", Value::str(e)),
                        ("%txt_extension", Value::str("txt")),
                    ],
                ));
            }
        }
    }
    Ok(joined)
}

/// `Bytes::validate()`: a number with an optional unit.
#[must_use]
pub fn valid_bytes(value: &str) -> bool {
    let v = value.trim();
    let digits_end = v
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(v.len());
    let (num, unit) = v.split_at(digits_end);
    if num.is_empty() || num.parse::<f64>().is_err() {
        return false;
    }
    let unit = unit.trim().to_ascii_lowercase();
    unit.is_empty()
        || [
            "b",
            "byte",
            "bytes",
            "k",
            "kb",
            "kilobyte",
            "kilobytes",
            "m",
            "mb",
            "megabyte",
            "megabytes",
            "g",
            "gb",
            "gigabyte",
            "gigabytes",
            "t",
            "tb",
            "terabyte",
            "terabytes",
            "p",
            "pb",
            "e",
            "eb",
            "z",
            "zb",
            "y",
            "yb",
        ]
        .contains(&unit.as_str())
}

/// The empty check of a submitted value (`array_filter()` of checkboxes).
#[must_use]
pub fn checked_values(v: &Value) -> PhpArray {
    let mut out = PhpArray::new();
    if let Value::Array(a) = v {
        for (k, x) in a.iter() {
            if !php_empty(x) {
                out.insert(k.clone(), x.clone());
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(r: &[(&str, &str, i64)]) -> Vec<(String, String, i64)> {
        r.iter()
            .map(|(k, l, w)| ((*k).to_owned(), (*l).to_owned(), *w))
            .collect()
    }

    #[test]
    fn allowed_values_are_extracted_like_php() {
        let ok = validate_allowed_values(
            "list_string",
            &rows(&[("a", "Alpha", 0), ("b", "Beta", -1), ("", "", 0)]),
            false,
        )
        .unwrap();
        assert_eq!(
            ok,
            vec![("b".into(), "Beta".into()), ("a".into(), "Alpha".into())]
        );
        let err = validate_allowed_values("list_integer", &rows(&[("x", "X", 0)]), false);
        assert_eq!(
            err.map_err(|e| php::to_str(&e)),
            Err("Allowed values list: keys must be integers.".to_owned())
        );
        let label_only = validate_allowed_values(
            "list_integer",
            &rows(&[("", "One", 0), ("", "Two", 0)]),
            false,
        )
        .unwrap();
        assert_eq!(
            label_only,
            vec![("0".into(), "One".into()), ("1".into(), "Two".into())]
        );
        assert_eq!(
            php::to_str(
                &allowed_values_config("list_integer", &[("1".into(), "One".into())])
                    .as_array()
                    .and_then(|a| a.get(0))
                    .and_then(Value::as_array)
                    .and_then(|a| a.get("value"))
                    .cloned()
                    .unwrap()
            ),
            "1"
        );
    }

    #[test]
    fn extensions_are_normalized_and_checked() {
        assert_eq!(
            validate_extensions("TXT, pdf  .doc", false).unwrap(),
            "txt pdf doc"
        );
        assert!(validate_extensions("p..df", false).is_err());
        assert!(validate_extensions("php", false).is_err());
        assert_eq!(validate_extensions("php txt", false).unwrap(), "php txt");
        assert!(valid_bytes("80 KB"));
        assert!(!valid_bytes("lots"));
    }
}
