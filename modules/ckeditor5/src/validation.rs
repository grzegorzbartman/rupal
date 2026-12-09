//! The validation constraints of CKEditor 5's config
//! (`Plugin/Validation/Constraint/*`), registered with rupal-config's
//! validator ([`rupal_config::schema::ModuleConstraint`]): they check
//! `editor.editor.*` and the text editor + text format pair
//! (`ckeditor5_valid_pair__format_and_editor`, [`validate_pair`]) with
//! PHP's messages.
//!
//! Ported: `CKEditor5Element`, `CKEditor5ToolbarItem`,
//! `CKEditor5ToolbarItemConditionsMet`, `CKEditor5EnabledConfigurablePlugins`,
//! `CKEditor5ToolbarItemDependencyConstraint`, `UniqueLabelInList`,
//! `SourceEditingRedundantTags`, `SourceEditingPreventSelfXssConstraint`,
//! `CKEditor5FundamentalCompatibility`, `CKEditor5MediaAndFilterSettingsInSync`.
//! `StyleSensibleElement` (the Style plugin) is not: it stays unsupported.
//!
//! A constraint that needs the text format of an `editor.editor.*` object
//! (`FilterFormat::load()`) or the module list asks the services; when they
//! do not know it, the constraint is reported as unsupported.

use rupal_config::schema::{
    ConstraintContext, ModuleChoices, ModuleConstraint, SchemaRegistry, TypedConfig,
    ValidationException, ValidationServices, Violation,
};
use rupal_module_editor::EditorEntity;
use rupal_module_filter::{FilterConfig, TextFormat};
use rupal_php_compat::{PhpArray, Value};

use crate::definitions::{Ckeditor5PluginDefinition, definitions};
use crate::html_restrictions::{AttrRestriction, HtmlRestrictions, TagRestriction};
use crate::manager::{default_configuration, enabled_definitions_in, get_provided_elements};

/// `FilterInterface::TYPE_*` of the core filters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FilterType {
    MarkupLanguage,
    HtmlRestrictor,
    TransformReversible,
    TransformIrreversible,
}

fn filter_type(id: &str) -> FilterType {
    match id {
        "filter_autop" | "filter_url" => FilterType::MarkupLanguage,
        "filter_html" | "filter_html_escape" | "filter_null" => FilterType::HtmlRestrictor,
        "filter_htmlcorrector" | "filter_html_image_secure" => FilterType::TransformIrreversible,
        _ => FilterType::TransformReversible,
    }
}

fn text(v: Option<&Value>) -> String {
    v.and_then(rupal_typed_data::php::to_string)
        .unwrap_or_default()
}

fn arr(v: Option<&Value>) -> PhpArray {
    match v {
        Some(Value::Array(a)) => a.clone(),
        _ => PhpArray::new(),
    }
}

/// `FilterHtml::getHTMLRestrictions()['allowed']` (with its global `*`
/// attributes).
fn filter_html_allowed(allowed_html: &str) -> Vec<(String, TagRestriction)> {
    // `<*` and `<$...` are no tags for FilterHtml's HTML5 parser.
    let mut elements: Vec<(String, TagRestriction)> = HtmlRestrictions::from_string(allowed_html)
        .elements
        .into_iter()
        .filter(|(t, _)| t != "*" && !t.starts_with('$'))
        .collect();
    elements.push((
        "*".into(),
        TagRestriction::Attrs(vec![
            ("style".into(), AttrRestriction::Bool(false)),
            ("on*".into(), AttrRestriction::Bool(false)),
            ("lang".into(), AttrRestriction::Bool(true)),
            (
                "dir".into(),
                AttrRestriction::Values(vec!["ltr".into(), "rtl".into()]),
            ),
        ]),
    ));
    elements
}

/// `FilterInterface::getHTMLRestrictions()['allowed']` of a filter (`None`:
/// `FALSE`, no restrictions).
fn filter_allowed(filter: &FilterConfig) -> Option<Vec<(String, TagRestriction)>> {
    match filter.id.as_str() {
        "filter_html" => Some(filter_html_allowed(&text(
            filter.settings.get("allowed_html"),
        ))),
        "filter_html_escape" | "filter_null" => Some(Vec::new()),
        _ => None,
    }
}

/// `HTMLRestrictions::fromFilterPluginInstance($filter)`.
#[must_use]
pub fn filter_restrictions(filter: &FilterConfig) -> HtmlRestrictions {
    HtmlRestrictions::from_allowed(filter_allowed(filter))
}

/// `HTMLRestrictions::fromTextFormat($format)` (`FilterFormat::
/// getHtmlRestrictions()`: the intersection of the enabled HTML restrictor
/// filters' restrictions; none: unrestricted).
#[must_use]
pub fn format_restrictions(format: &TextFormat) -> HtmlRestrictions {
    let mut result: Option<Vec<(String, TagRestriction)>> = None;
    for f in format
        .filters
        .iter()
        .filter(|f| f.status && filter_type(&f.id) == FilterType::HtmlRestrictor)
    {
        let Some(new) = filter_allowed(f) else {
            continue;
        };
        result = Some(match result {
            None => new,
            Some(current) => {
                let mut out = Vec::new();
                for (tag, attrs) in current {
                    let Some(theirs) = new.iter().find(|(t, _)| *t == tag).map(|(_, r)| r) else {
                        if tag == "*" {
                            out.push((tag, attrs));
                        }
                        continue;
                    };
                    let merged = match (&attrs, theirs) {
                        (TagRestriction::Bool(false), _) => attrs.clone(),
                        (TagRestriction::Bool(true), _) => theirs.clone(),
                        (TagRestriction::Attrs(_), TagRestriction::Bool(false)) => theirs.clone(),
                        (TagRestriction::Attrs(_), TagRestriction::Bool(true)) => attrs.clone(),
                        (TagRestriction::Attrs(a), TagRestriction::Attrs(b)) => {
                            TagRestriction::Attrs(
                                a.iter()
                                    .filter_map(|(n, r)| {
                                        let other = b.iter().find(|(m, _)| m == n)?;
                                        Some((
                                            n.clone(),
                                            if *r == other.1 {
                                                r.clone()
                                            } else {
                                                AttrRestriction::Bool(false)
                                            },
                                        ))
                                    })
                                    .collect(),
                            )
                        }
                    };
                    out.push((tag, merged));
                }
                if out.len() == 1 && out[0].0 == "*" {
                    out.clear();
                }
                out
            }
        });
    }
    HtmlRestrictions::from_allowed(result)
}

/// The text editor of a validation context
/// (`TextEditorObjectDependentValidatorTrait::createTextEditorObjectFromContext()`)
/// with its format and the plugin definitions.
struct TextEditor {
    editor: EditorEntity,
    format: TextFormat,
    all: std::sync::Arc<Vec<Ckeditor5PluginDefinition>>,
}

impl TextEditor {
    fn enabled(&self) -> Option<Vec<Ckeditor5PluginDefinition>> {
        enabled_definitions_in(&self.all, &self.editor, &self.format, true).ok()
    }

    fn provided(
        &self,
        ids: &[String],
        with_editor: bool,
        resolve: bool,
        creatable_only: bool,
    ) -> Option<HtmlRestrictions> {
        // `!empty($plugin_ids)`: an empty list means every definition.
        let ids = (!ids.is_empty()).then_some(ids);
        let editor = with_editor.then_some((&self.editor, true));
        get_provided_elements(&self.all, ids, editor, resolve, creatable_only).ok()
    }
}

/// The plugin definitions of the site's modules (`None`: unknown).
fn all_definitions(
    services: &dyn ValidationServices,
) -> Option<std::sync::Arc<Vec<Ckeditor5PluginDefinition>>> {
    definitions(&services.module_list()?).ok()
}

fn text_editor(cx: &ConstraintContext<'_>) -> Option<TextEditor> {
    let root = arr(Some(cx.root_value()));
    let format = if cx.root_type() == PAIR_TYPE {
        let mut data = PhpArray::new();
        data.insert("filters", Value::Array(arr(root.get("filters"))));
        TextFormat::from_config(&data)
    } else {
        let id = text(root.get("format"));
        match cx.services.config_data(&format!("filter.format.{id}"))? {
            Some(data) => TextFormat::from_config(&data),
            None => TextFormat::from_config(&PhpArray::new()),
        }
    };
    // Editor::__construct(): `$this->settings += $plugin->getDefaultSettings()`.
    let mut settings = arr(root.get("settings"));
    for (k, v) in default_settings().iter() {
        if !settings.contains_key(k.clone()) {
            settings.insert(k.clone(), v.clone());
        }
    }
    Some(TextEditor {
        editor: EditorEntity {
            format: String::new(),
            editor: "ckeditor5".into(),
            settings,
            image_upload: arr(root.get("image_upload")),
        },
        format,
        all: all_definitions(cx.services)?,
    })
}

/// `CKEditor5::getDefaultSettings()`.
#[must_use]
pub fn default_settings() -> PhpArray {
    let mut items = PhpArray::new();
    for i in ["heading", "bold", "italic"] {
        items.push(Value::str(i));
    }
    let mut toolbar = PhpArray::new();
    toolbar.insert("items", Value::Array(items));
    let mut plugins = PhpArray::new();
    plugins.insert(
        "ckeditor5_heading",
        Value::Array(
            default_configuration("Drupal\\ckeditor5\\Plugin\\CKEditor5Plugin\\Heading")
                .unwrap_or_default(),
        ),
    );
    let mut settings = PhpArray::new();
    settings.insert("toolbar", Value::Array(toolbar));
    settings.insert("plugins", Value::Array(plugins));
    settings
}

/// The type of the pair (`CKEditor5::validatePair()`).
pub const PAIR_TYPE: &str = "ckeditor5_valid_pair__format_and_editor";

fn opt(cx: &ConstraintContext<'_>, key: &str, default: &str) -> String {
    cx.options
        .get(key)
        .and_then(Value::as_str)
        .map_or_else(|| default.to_owned(), str::to_owned)
}

/// A `string` parameter under `strict_types`: anything else is PHP's
/// `TypeError`.
fn string_value(cx: &ConstraintContext<'_>, what: &str) -> Result<String, ValidationException> {
    match cx.value {
        Value::String(s) => Ok(String::from_utf8_lossy(s).into_owned()),
        _ => Err(ValidationException(format!("TypeError: {what}"))),
    }
}

fn is_configurable(def: &Ckeditor5PluginDefinition) -> bool {
    default_configuration(&def.class).is_some()
}

fn has_conditions(def: &Ckeditor5PluginDefinition) -> bool {
    def.conditions.is_some()
}

/// `CKEditor5ElementConstraintValidator`.
fn element(cx: &mut ConstraintContext<'_>) -> Result<(), ValidationException> {
    let element = string_value(cx, "CKEditor5ElementConstraintValidator")?;
    let parsed = HtmlRestrictions::from_string(&element);
    let resolved = parsed.allowed_elements(true);
    if parsed.allows_nothing()
        || resolved.len() > 1
        || parsed.to_ckeditor5_elements_array().first() != Some(&element)
    {
        let msg = opt(
            cx,
            "message",
            "The following tag is not valid HTML: %provided_element.",
        );
        cx.add(&msg, &[("%provided_element", element.clone())]);
    }
    let Some(Value::Array(required)) = cx.options.get("requiredAttributes").cloned() else {
        return Ok(());
    };
    let Some((_, restrictions)) = resolved.first() else {
        return Err(ValidationException("no element".into()));
    };
    for (_, r) in required.iter() {
        let r = arr(Some(r));
        let name = text(r.get("attributeName"));
        let values = match restrictions {
            TagRestriction::Attrs(list) => list.iter().find(|(n, _)| *n == name).map(|(_, v)| v),
            TagRestriction::Bool(_) => None,
        };
        let Some(values) = values else {
            let msg = opt(
                cx,
                "missingRequiredAttributeMessage",
                "The following tag is missing the required attribute <code>@required_attribute_name</code>: <code>@provided_element</code>.",
            );
            cx.add(
                &msg,
                &[
                    ("@provided_element", element.clone()),
                    ("@required_attribute_name", name.clone()),
                ],
            );
            continue;
        };
        if let Some(min) = r.get("minAttributeValueCount") {
            let min = rupal_typed_data::php::to_string(min)
                .and_then(|m| m.parse::<usize>().ok())
                .unwrap_or(0);
            let count = match values {
                AttrRestriction::Values(v) => Some(v.len()),
                AttrRestriction::Bool(_) => None,
            };
            if count.is_none_or(|c| c < min) {
                let msg = opt(
                    cx,
                    "requiredAttributeMinValuesMessage",
                    "The following tag does not have the minimum of @min_attribute_value_count allowed values for the required attribute <code>@required_attribute_name</code>: <code>@provided_element</code>.",
                );
                cx.add(
                    &msg,
                    &[
                        ("@provided_element", element.clone()),
                        ("@required_attribute_name", name.clone()),
                        ("@min_attribute_value_count", min.to_string()),
                    ],
                );
            }
        }
    }
    Ok(())
}

/// `ToolbarItemConstraintValidator`.
fn toolbar_item(cx: &mut ConstraintContext<'_>) -> Result<(), ValidationException> {
    if matches!(cx.value, Value::Null) {
        return Ok(());
    }
    let item = string_value(cx, "ToolbarItemConstraintValidator::isValidToolbarItem()")?;
    if item == "|" || item == "-" {
        return Ok(());
    }
    let Some(all) = all_definitions(cx.services) else {
        cx.unsupported();
        return Ok(());
    };
    if !all.iter().any(|d| d.toolbar_items.contains(&item)) {
        let msg = opt(
            cx,
            "message",
            "The provided toolbar item %toolbar_item is not valid.",
        );
        cx.add(&msg, &[("%toolbar_item", item)]);
    }
    Ok(())
}

/// `ToolbarItemConditionsMetConstraintValidator`.
fn toolbar_item_conditions_met(cx: &mut ConstraintContext<'_>) -> Result<(), ValidationException> {
    let item = string_value(
        cx,
        "ToolbarItemConditionsMetConstraintValidator::findDefinitionForToolbarItem()",
    )?;
    let Some(all) = all_definitions(cx.services) else {
        cx.unsupported();
        return Ok(());
    };
    let Some(def) = all
        .iter()
        .find(|d| d.toolbar_items.contains(&item))
        .cloned()
    else {
        return Ok(());
    };
    let Some(conditions) = def.conditions.clone() else {
        return Ok(());
    };
    let label = def
        .toolbar_item_labels
        .iter()
        .find(|(i, _)| *i == item)
        .map(|(_, l)| l.clone())
        .unwrap_or_default();
    let Some(editor) = text_editor(cx) else {
        cx.unsupported();
        return Ok(());
    };
    for (kind, required) in &conditions {
        match kind.as_str() {
            "imageUploadStatus" => {
                let ok = editor.editor.image_upload.get("status").is_some_and(|s| {
                    !matches!(s, Value::Null) && rupal_typed_data::php::to_bool(s)
                });
                if !ok {
                    let msg = opt(
                        cx,
                        "imageUploadStatusRequiredMessage",
                        "The %toolbar_item toolbar item requires image uploads to be enabled.",
                    );
                    cx.add(&msg, &[("%toolbar_item", label.clone())]);
                }
            }
            "filter" => {
                let id = text(Some(required));
                let enabled = editor.format.filters.iter().any(|f| f.id == id && f.status);
                if !enabled {
                    let modules = cx.services.module_list().unwrap_or_default();
                    let exists = rupal_module_filter::format_form::definitions(&modules)
                        .iter()
                        .any(|d| d.id == id);
                    let filter_label = if exists {
                        rupal_module_filter::admin::filter_title(&id).to_owned()
                    } else {
                        id.clone()
                    };
                    let msg = opt(
                        cx,
                        "filterRequiredMessage",
                        "The %toolbar_item toolbar item requires the %filter filter to be enabled.",
                    );
                    cx.add(
                        &msg,
                        &[("%toolbar_item", label.clone()), ("%filter", filter_label)],
                    );
                }
            }
            "plugins" => {
                let Some(enabled) = editor.enabled() else {
                    cx.unsupported();
                    return Ok(());
                };
                if enabled.iter().any(|d| d.id == def.id) {
                    continue;
                }
                let required: Vec<String> = match required {
                    Value::Array(a) => a.iter().map(|(_, v)| text(Some(v))).collect(),
                    _ => Vec::new(),
                };
                let missing: Vec<String> = required
                    .iter()
                    .filter(|p| !enabled.iter().any(|d| d.id == **p))
                    .map(|p| {
                        all.iter()
                            .find(|d| d.id == *p)
                            .map_or_else(|| p.clone(), |d| d.label.clone())
                    })
                    .collect();
                let (key, param, default) = if missing.len() == 1 {
                    (
                        "singleMissingRequiredPluginMessage",
                        "%plugin",
                        "The %toolbar_item toolbar item requires the %plugin plugin to be enabled.",
                    )
                } else {
                    (
                        "multipleMissingRequiredPluginMessage",
                        "%plugins",
                        "The %toolbar_item toolbar item requires the %plugins plugins to be enabled.",
                    )
                };
                let msg = opt(cx, key, default);
                cx.add(
                    &msg,
                    &[
                        ("%toolbar_item", label.clone()),
                        (param, missing.join(", ")),
                    ],
                );
            }
            _ => {}
        }
    }
    Ok(())
}

/// `EnabledConfigurablePluginsConstraintValidator`.
fn enabled_configurable_plugins(cx: &mut ConstraintContext<'_>) -> Result<(), ValidationException> {
    let Some(editor) = text_editor(cx) else {
        cx.unsupported();
        return Ok(());
    };
    let Some(enabled) = editor.enabled() else {
        cx.unsupported();
        return Ok(());
    };
    let plugin_settings = arr(arr(Some(cx.root_value())).get("settings"));
    let plugin_settings = arr(plugin_settings.get("plugins"));
    for def in enabled.iter().filter(|d| is_configurable(d)) {
        if default_configuration(&def.class).is_some_and(|c| c.is_empty()) {
            continue;
        }
        let set = plugin_settings
            .get(def.id.as_str())
            .is_some_and(|v| !rupal_render::markup::php_empty(v));
        if !set {
            let msg = opt(
                cx,
                "message",
                "Configuration for the enabled plugin \"%plugin_label\" (%plugin_id) is missing.",
            );
            cx.add_at(
                &format!("plugins.{}", def.id),
                &msg,
                &[
                    ("%plugin_label", def.label.clone()),
                    ("%plugin_id", def.id.clone()),
                ],
            );
        }
    }
    Ok(())
}

/// `ToolbarItemDependencyConstraintValidator`.
fn toolbar_item_dependency(cx: &mut ConstraintContext<'_>) -> Result<(), ValidationException> {
    let item = opt(cx, "toolbarItem", "");
    let settings = arr(arr(Some(cx.root_value())).get("settings"));
    let items = arr(arr(settings.get("toolbar")).get("items"));
    let present = items
        .iter()
        .any(|(_, v)| matches!(v, Value::String(s) if *s == item.as_bytes()));
    if !present {
        let msg = opt(
            cx,
            "message",
            "Depends on %toolbar_item, which is not enabled.",
        );
        cx.add(&msg, &[("%toolbar_item", item)]);
    }
    Ok(())
}

/// `UniqueLabelInListConstraintValidator`.
fn unique_label_in_list(cx: &mut ConstraintContext<'_>) -> Result<(), ValidationException> {
    let Value::Array(list) = cx.value else {
        return Ok(());
    };
    let key = opt(cx, "labelKey", "");
    // array_column() + array_count_values() (int and string values only).
    let mut counts: Vec<(String, usize)> = Vec::new();
    for (_, row) in list.iter() {
        let Value::Array(row) = row else { continue };
        let label = match row.get(key.as_str()) {
            Some(Value::String(s)) => String::from_utf8_lossy(s).into_owned(),
            Some(Value::Int(i)) => i.to_string(),
            _ => continue,
        };
        match counts.iter_mut().find(|(l, _)| *l == label) {
            Some((_, n)) => *n += 1,
            None => counts.push((label, 1)),
        }
    }
    let msg = opt(cx, "message", "The label %label is not unique.");
    for (label, n) in counts {
        if n > 1 {
            cx.add(&msg, &[("%label", label)]);
        }
    }
    Ok(())
}

/// PHP `==` of two tag restriction lists (order-insensitive).
fn loose_equal(a: &[(String, TagRestriction)], b: &[(String, TagRestriction)]) -> bool {
    fn attrs_eq(x: &[(String, AttrRestriction)], y: &[(String, AttrRestriction)]) -> bool {
        x.len() == y.len()
            && x.iter().all(|(n, r)| {
                y.iter()
                    .find(|(m, _)| m == n)
                    .is_some_and(|(_, s)| match (r, s) {
                        (AttrRestriction::Values(p), AttrRestriction::Values(q)) => {
                            p.len() == q.len() && p.iter().all(|v| q.contains(v))
                        }
                        (AttrRestriction::Bool(p), AttrRestriction::Bool(q)) => p == q,
                        // `TRUE == [..]` for a non-empty array.
                        (AttrRestriction::Bool(p), AttrRestriction::Values(q))
                        | (AttrRestriction::Values(q), AttrRestriction::Bool(p)) => {
                            *p == !q.is_empty()
                        }
                    })
            })
    }
    a.len() == b.len()
        && a.iter().all(|(t, r)| {
            b.iter()
                .find(|(u, _)| u == t)
                .is_some_and(|(_, s)| match (r, s) {
                    (TagRestriction::Attrs(p), TagRestriction::Attrs(q)) => attrs_eq(p, q),
                    (TagRestriction::Bool(p), TagRestriction::Bool(q)) => p == q,
                    (TagRestriction::Bool(p), TagRestriction::Attrs(q))
                    | (TagRestriction::Attrs(q), TagRestriction::Bool(p)) => *p == !q.is_empty(),
                })
        })
}

/// `pluginsSupplyingTagsMessage()`.
fn plugins_supplying_tags_message(
    overlap: &HtmlRestrictions,
    plugins: &[Ckeditor5PluginDefinition],
    enabled_restrictions: &HtmlRestrictions,
) -> String {
    let mut by_label: Vec<(String, Vec<String>)> = Vec::new();
    for def in plugins {
        let Some(elements) = &def.elements else {
            continue;
        };
        let mut capabilities = HtmlRestrictions::from_string(&elements.join(" "));
        if !capabilities.wildcard_subset().allows_nothing() {
            capabilities = capabilities
                .merge(enabled_restrictions)
                .diff(enabled_restrictions);
        }
        if !overlap.diff(&capabilities).allows_nothing() {
            continue;
        }
        for element in capabilities
            .intersect(overlap)
            .to_ckeditor5_elements_array()
        {
            match by_label.iter_mut().find(|(l, _)| *l == def.label) {
                Some((_, list)) => list.push(element),
                None => by_label.push((def.label.clone(), vec![element])),
            }
        }
    }
    let mut out = String::new();
    for (label, tags) in by_label {
        out.push_str(&format!("{label} ({}), ", tags.join(", ")));
    }
    out.trim_matches([' ', ',']).to_owned()
}

/// `SourceEditingRedundantTagsConstraintValidator`.
fn source_editing_redundant_tags(
    cx: &mut ConstraintContext<'_>,
) -> Result<(), ValidationException> {
    if rupal_render::markup::php_empty(cx.value) {
        return Ok(());
    }
    let value = string_value(cx, "HTMLRestrictions::fromString()")?;
    let Some(editor) = text_editor(cx) else {
        cx.unsupported();
        return Ok(());
    };
    let Some(enabled) = editor.enabled() else {
        cx.unsupported();
        return Ok(());
    };
    let other_enabled: Vec<Ckeditor5PluginDefinition> = enabled
        .iter()
        .filter(|d| d.id != "ckeditor5_sourceEditing")
        .cloned()
        .collect();
    let enableable_disabled: Vec<Ckeditor5PluginDefinition> = editor
        .all
        .iter()
        .filter(|d| !enabled.iter().any(|e| e.id == d.id))
        .filter(|d| !d.toolbar_items.is_empty() && !has_conditions(d))
        .cloned()
        .collect();
    let other_ids: Vec<String> = other_enabled.iter().map(|d| d.id.clone()).collect();
    let disabled_ids: Vec<String> = enableable_disabled.iter().map(|d| d.id.clone()).collect();
    let provided = |ids: &[String], with_editor: bool, resolve: bool, creatable: bool| {
        editor.provided(ids, with_editor, resolve, creatable)
    };
    let (
        Some(enabled_elements),
        Some(all_enabled_elements),
        Some(disabled_elements),
        Some(enabled_plain),
        Some(disabled_plain),
    ) = (
        provided(&other_ids, true, false, false),
        provided(&other_ids, false, true, false),
        provided(&disabled_ids, true, false, false),
        provided(&other_ids, true, false, true),
        provided(&disabled_ids, true, false, true),
    )
    else {
        cx.unsupported();
        return Ok(());
    };
    let enabled_optional = all_enabled_elements.diff(&enabled_elements);
    let source = HtmlRestrictions::from_string(&value);
    if source.allowed_elements(true).len() != 1 {
        return Ok(());
    }
    let enabled_overlap = enabled_elements.intersect(&source);
    let optional_overlap = enabled_optional.intersect(&source);
    let disabled_overlap = disabled_elements
        .merge(&enabled_elements)
        .intersect(&source)
        .diff(&enabled_overlap);
    let messages = [
        (
            "enabledPluginsMessage",
            "The following @element_type(s) are already supported by enabled plugins and should not be added to the Source Editing \"Manually editable HTML tags\" field: %overlapping_tags.",
        ),
        (
            "enabledPluginsOptionalMessage",
            "The following @element_type(s) can optionally be supported by enabled plugins and should not be added to the Source Editing \"Manually editable HTML tags\" field: %overlapping_tags.",
        ),
        (
            "availablePluginsMessage",
            "The following @element_type(s) are already supported by available plugins and should not be added to the Source Editing \"Manually editable HTML tags\" field. Instead, enable the following plugins to support these @element_types: %overlapping_tags.",
        ),
    ];
    for (i, overlap) in [enabled_overlap, optional_overlap, disabled_overlap]
        .iter()
        .enumerate()
    {
        if overlap.allows_nothing() {
            continue;
        }
        let checking_enabled = i < 2;
        let (plugins, plain_tags) = if checking_enabled {
            (&other_enabled, &enabled_plain)
        } else {
            (&enableable_disabled, &disabled_plain)
        };
        let report = plugins_supplying_tags_message(overlap, plugins, &enabled_elements);
        let Some((overlap_tag, overlap_restriction)) = overlap.elements.first().cloned() else {
            continue;
        };
        let is_attr_overlap = matches!(overlap_restriction, TagRestriction::Attrs(_));
        if is_attr_overlap && loose_equal(&source.diff(overlap).elements, &source.elements) {
            continue;
        }
        if !is_attr_overlap {
            let plain_only = !matches!(source.get(&overlap_tag), Some(TagRestriction::Attrs(_)));
            if !plain_only || overlap.intersect(plain_tags).allows_nothing() {
                continue;
            }
        }
        let element_type = if is_attr_overlap { "attribute" } else { "tag" };
        let (key, default) = messages[i];
        let msg = opt(cx, key, default);
        cx.add(
            &msg,
            &[
                (
                    "@element_type",
                    rupal_typed_data::php::to_string(&rupal_form::php::t(element_type, &[]))
                        .unwrap_or_else(|| element_type.to_owned()),
                ),
                ("%overlapping_tags", report),
            ],
        );
    }
    Ok(())
}

/// `SourceEditingPreventSelfXssConstraintValidator`.
fn source_editing_prevent_self_xss(
    cx: &mut ConstraintContext<'_>,
) -> Result<(), ValidationException> {
    if rupal_render::markup::php_empty(cx.value) {
        return Ok(());
    }
    let value = string_value(cx, "HTMLRestrictions::fromString()")?;
    let restrictions = HtmlRestrictions::from_string(&value);
    if restrictions.allows_nothing() || restrictions.allowed_elements(true).len() > 1 {
        return Ok(());
    }
    let Some((_, TagRestriction::Attrs(attributes))) = restrictions.elements.first() else {
        return Ok(());
    };
    let Some(editor) = text_editor(cx) else {
        cx.unsupported();
        return Ok(());
    };
    let format = format_restrictions(&editor.format);
    let forbidden: Vec<String> = match format
        .allowed_elements(true)
        .into_iter()
        .find(|(t, _)| t == "*")
    {
        Some((_, TagRestriction::Attrs(list))) => list
            .into_iter()
            .filter(|(_, r)| *r == AttrRestriction::Bool(false))
            .map(|(n, _)| n)
            .collect(),
        _ => Vec::new(),
    };
    let msg = opt(
        cx,
        "message",
        "The following tag in the Source Editing \"Manually editable HTML tags\" field is a security risk: %dangerous_tag.",
    );
    for name in forbidden {
        let hit = if name.contains('*') {
            let matches = crate::html_restrictions::wildcard_matcher(&name);
            attributes.iter().any(|(a, _)| matches(a))
        } else {
            attributes.iter().any(|(a, _)| *a == name)
        };
        if hit {
            cx.add(&msg, &[("%dangerous_tag", value.clone())]);
        }
    }
    Ok(())
}

/// `FundamentalCompatibilityConstraintValidator::FUNDAMENTAL_CKEDITOR5_PLUGINS`.
const FUNDAMENTAL: [&str; 2] = ["ckeditor5_essentials", "ckeditor5_paragraph"];

/// `FundamentalCompatibilityConstraintValidator`.
fn fundamental_compatibility(cx: &mut ConstraintContext<'_>) -> Result<(), ValidationException> {
    let Some(editor) = text_editor(cx) else {
        cx.unsupported();
        return Ok(());
    };
    let enabled_filters: Vec<FilterConfig> = editor
        .format
        .filters
        .iter()
        .filter(|f| f.status)
        .cloned()
        .collect();
    let label = |f: &FilterConfig| rupal_module_filter::admin::filter_title(&f.id).to_owned();
    // checkNoMarkupFilters().
    for f in enabled_filters
        .iter()
        .filter(|f| filter_type(&f.id) == FilterType::MarkupLanguage)
    {
        if f.id == "filter_autop" || f.id == "filter_url" {
            continue;
        }
        let msg = opt(
            cx,
            "noMarkupFiltersMessage",
            "CKEditor 5 only works with HTML-based text formats. The \"%filter_label\" (%filter_plugin_id) filter implies this text format is not HTML anymore.",
        );
        cx.add(
            &msg,
            &[
                ("%filter_label", label(f)),
                ("%filter_plugin_id", f.id.clone()),
            ],
        );
    }
    if cx.violation_count() > 0 {
        return Ok(());
    }
    // checkHtmlRestrictionsAreCompatible().
    let html_restrictions = format_restrictions(&editor.format);
    if !html_restrictions.is_unrestricted() {
        let ids: Vec<String> = FUNDAMENTAL.iter().map(|s| (*s).to_owned()).collect();
        let Some(fundamental) = editor.provided(&ids, false, true, false) else {
            cx.unsupported();
            return Ok(());
        };
        if !fundamental.diff(&html_restrictions).allows_nothing() {
            let offending = enabled_filters.iter().find(|f| {
                filter_type(&f.id) == FilterType::HtmlRestrictor
                    && filter_allowed(f).is_some()
                    && !fundamental.diff(&filter_restrictions(f)).allows_nothing()
            });
            let Some(f) = offending else {
                return Err(ValidationException(
                    "This text format does not have a \"tags allowed\" restriction that excludes the required tags.".into(),
                ));
            };
            let msg = opt(
                cx,
                "nonAllowedElementsMessage",
                "CKEditor 5 needs at least the &lt;p&gt; and &lt;br&gt; tags to be allowed to be able to function. They are not allowed by the \"%filter_label\" (%filter_plugin_id) filter.",
            );
            cx.add(
                &msg,
                &[
                    ("%filter_label", label(f)),
                    ("%filter_plugin_id", f.id.clone()),
                ],
            );
        }
    }
    if cx.violation_count() > 0 {
        return Ok(());
    }
    let Some(enabled) = editor.enabled() else {
        cx.unsupported();
        return Ok(());
    };
    let enabled_ids: Vec<String> = enabled.iter().map(|d| d.id.clone()).collect();
    // checkAllHtmlTagsAreCreatable().
    if !enabled_ids
        .iter()
        .any(|i| i == "ckeditor5_arbitraryHtmlSupport")
    {
        let (Some(tags_and_attributes), Some(creatable)) = (
            editor.provided(&enabled_ids, true, true, false),
            editor.provided(&enabled_ids, true, false, true),
        ) else {
            cx.unsupported();
            return Ok(());
        };
        let needed = tags_and_attributes.extract_plain_tags_subset();
        let non_creatable = needed.diff(&creatable);
        for tag in non_creatable.to_ckeditor5_elements_array() {
            let needle = HtmlRestrictions::from_string(&tag);
            let plugin = enabled.iter().find(|d| {
                d.elements.is_some()
                    && editor
                        .provided(std::slice::from_ref(&d.id), true, false, false)
                        .is_some_and(|h| {
                            !h.extract_plain_tags_subset()
                                .intersect(&needle)
                                .allows_nothing()
                        })
            });
            let Some(plugin) = plugin else {
                return Err(ValidationException("no plugin provides the tag".into()));
            };
            let Some(provided) =
                editor.provided(std::slice::from_ref(&plugin.id), true, false, false)
            else {
                cx.unsupported();
                return Ok(());
            };
            let all_attributes = HtmlRestrictions::new(
                needle
                    .allowed_elements(true)
                    .into_iter()
                    .map(|(t, _)| (t, TagRestriction::Bool(true)))
                    .collect(),
            );
            let attributes_on_tag = provided.intersect(&all_attributes);
            let msg = opt(
                cx,
                "nonCreatableTagMessage",
                "The %plugin plugin needs another plugin to create <code>@non_creatable_tag</code>, for it to be able to create the following attributes: <code>@attributes_on_tag</code>. Enable a plugin that supports creating this tag. If none exists, you can configure the Source Editing plugin to support it.",
            );
            let params = [
                ("@non_creatable_tag", tag.clone()),
                ("%plugin", plugin.label.clone()),
                (
                    "@attributes_on_tag",
                    attributes_on_tag.to_ckeditor5_elements_array().join(", "),
                ),
            ];
            let subset_class = matches!(
                plugin.class.rsplit('\\').next(),
                Some("SourceEditing" | "Heading" | "ListPlugin" | "Media" | "Style" | "Alignment")
            ) && plugin
                .class
                .starts_with("Drupal\\ckeditor5\\Plugin\\CKEditor5Plugin\\");
            if subset_class {
                cx.add_at(&format!("settings.plugins.{}", plugin.id), &msg, &params);
            } else if !plugin.toolbar_items.is_empty() {
                let index = crate::manager::toolbar_items(&editor.editor)
                    .iter()
                    .position(|i| plugin.toolbar_items.contains(i))
                    .unwrap_or(0);
                cx.add_at(&format!("settings.toolbar.items.{index}"), &msg, &params);
            } else {
                cx.add(&msg, &params);
            }
        }
    }
    // checkHtmlRestrictionsMatch().
    let Some(provided) = editor.provided(&enabled_ids, true, true, false) else {
        cx.unsupported();
        return Ok(());
    };
    for f in enabled_filters
        .iter()
        .filter(|f| filter_type(&f.id) == FilterType::HtmlRestrictor)
    {
        let allowed = filter_restrictions(f);
        let diff_allowed = allowed.diff(&provided);
        let diff_elements = provided.diff(&allowed);
        let list = provided.to_ckeditor5_elements_array().join(" ");
        if !diff_allowed.allows_nothing() {
            let msg = opt(
                cx,
                "notSupportedElementsMessage",
                "The current CKEditor 5 build requires the following elements and attributes: <br><code>@list</code><br>The following elements are not supported: <br><code>@diff</code>",
            );
            cx.add_at(
                &format!("filters.{}", f.id),
                &msg,
                &[
                    ("@list", list.clone()),
                    (
                        "@diff",
                        diff_allowed.to_ckeditor5_elements_array().join(" "),
                    ),
                ],
            );
        }
        if !diff_elements.allows_nothing() {
            let msg = opt(
                cx,
                "missingElementsMessage",
                "The current CKEditor 5 build requires the following elements and attributes: <br><code>@list</code><br>The following elements are missing: <br><code>@diff</code>",
            );
            cx.add_at(
                &format!("filters.{}", f.id),
                &msg,
                &[
                    ("@list", list.clone()),
                    (
                        "@diff",
                        diff_elements.to_ckeditor5_elements_array().join(" "),
                    ),
                ],
            );
        }
    }
    Ok(())
}

/// `CKEditor5MediaAndFilterSettingsInSyncConstraintValidator`.
fn media_and_filter_settings_in_sync(
    cx: &mut ConstraintContext<'_>,
) -> Result<(), ValidationException> {
    let Some(editor) = text_editor(cx) else {
        cx.unsupported();
        return Ok(());
    };
    let plugins = arr(editor.editor.settings.get("plugins"));
    let Some(Value::Array(media)) = plugins.get("media_media") else {
        return Ok(());
    };
    let overrides = media
        .get("allow_view_mode_override")
        .is_some_and(|v| !rupal_render::markup::php_empty(v));
    let view_modes = editor
        .format
        .filters
        .iter()
        .find(|f| f.id == "media_embed")
        .map(|f| arr(f.settings.get("allowed_view_modes")).len())
        .unwrap_or(0);
    if overrides && view_modes < 2 {
        let msg = opt(
            cx,
            "message",
            "The CKEditor 5 \"%cke5_media_plugin_label\" plugin's \"%cke5_allow_view_mode_override_label\" setting should be in sync with the \"%filter_media_plugin_label\" filter's \"%filter_media_allowed_view_modes_label\" setting: when checked, two or more view modes must be allowed by the filter.",
        );
        let t = |s: &str| {
            rupal_typed_data::php::to_string(&rupal_form::php::t(s, &[])).unwrap_or_default()
        };
        cx.add(
            &msg,
            &[
                ("%cke5_media_plugin_label", t("Media")),
                (
                    "%cke5_allow_view_mode_override_label",
                    t("Allow the user to override the default view mode"),
                ),
                ("%filter_media_plugin_label", t("Embed media")),
                (
                    "%filter_media_allowed_view_modes_label",
                    "View modes selectable in the \"Edit media\" dialog".into(),
                ),
            ],
        );
    }
    Ok(())
}

/// `Heading::validChoices()`: the heading models without `paragraph`.
fn heading_choices() -> Vec<Value> {
    let defs = crate::definitions::declared("ckeditor5");
    let Some(def) = defs.iter().find(|d| d.id == "ckeditor5_heading") else {
        return Vec::new();
    };
    let options = arr(arr(def.config.get("heading")).get("options"));
    options
        .iter()
        .filter_map(|(_, o)| arr(Some(o)).get("model").map(|m| text(Some(m))))
        .filter(|m| m != "paragraph")
        .map(|m| Value::str(&m))
        .collect()
}

inventory::submit! {
    ModuleChoices {
        callback: "Drupal\\ckeditor5\\Plugin\\CKEditor5Plugin\\Heading::validChoices",
        choices: heading_choices,
    }
}

macro_rules! constraint {
    ($name:literal, $f:ident) => {
        inventory::submit! {
            ModuleConstraint { name: $name, validate: $f }
        }
    };
}

constraint!("CKEditor5Element", element);
constraint!("CKEditor5ToolbarItem", toolbar_item);
constraint!(
    "CKEditor5ToolbarItemConditionsMet",
    toolbar_item_conditions_met
);
constraint!(
    "CKEditor5EnabledConfigurablePlugins",
    enabled_configurable_plugins
);
constraint!(
    "CKEditor5ToolbarItemDependencyConstraint",
    toolbar_item_dependency
);
constraint!("UniqueLabelInList", unique_label_in_list);
constraint!("SourceEditingRedundantTags", source_editing_redundant_tags);
constraint!(
    "SourceEditingPreventSelfXssConstraint",
    source_editing_prevent_self_xss
);
constraint!(
    "CKEditor5FundamentalCompatibility",
    fundamental_compatibility
);
constraint!(
    "CKEditor5MediaAndFilterSettingsInSync",
    media_and_filter_settings_in_sync
);

/// `CKEditor5::validatePair($editor, $format, $all_compatibility_problems)`:
/// the violations of the pair (`settings`, `filters`, `image_upload`),
/// without the primitive type violations of the filters; only the
/// fundamental ones (at the root) unless `all`.
///
/// # Errors
///
/// A [`ValidationException`] (PHP throws).
pub fn validate_pair(
    registry: &SchemaRegistry,
    services: &dyn ValidationServices,
    editor: &EditorEntity,
    filters: &PhpArray,
    all: bool,
) -> Result<Vec<Violation>, ValidationException> {
    let mut data = PhpArray::new();
    data.insert("settings", Value::Array(editor.settings.clone()));
    data.insert("filters", Value::Array(filters.clone()));
    data.insert("image_upload", Value::Array(editor.image_upload.clone()));
    let tree = TypedConfig::create_from_name_and_data(registry, PAIR_TYPE, &Value::Array(data))
        .map_err(|e| ValidationException(e.to_string()))?;
    let report = rupal_config::schema::validate(registry, &tree, services)?;
    Ok(report
        .violations
        .into_iter()
        .filter(|v| {
            !(v.property_path.split('.').next() == Some("filters")
                && v.message == "This value should be of the correct primitive type.")
        })
        .filter(|v| all || v.property_path.is_empty())
        .collect())
}
