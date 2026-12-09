//! The CKEditor 5 settings of a text format's form: the subform of `CKEditor5::buildConfigurationForm()` without
//! JavaScript (the toolbar items as JSON, the settings forms of the
//! configurable plugins that `shouldHaveVisiblePluginSettingsForm()`
//! shows: heading, source editing, list, code block, image upload, image
//! resize), and `validateConfigurationForm()`: the plugin settings from the
//! submitted values, the eventual editor + text format pair
//! (`getEventualEditorWithPrimedFilterFormat()`), its validation
//! (`CKEditor5::validatePair()`, the constraints of [`crate::validation`])
//! with the violations mapped to form elements, the `allowed_html` that the
//! save stores (`getGeneratedAllowedHtmlValue()` and
//! `Ckeditor5Hooks::filterFormatEditFormSubmit()`) and the editor to save
//! (`submitConfigurationForm()`, `EditorHooks::
//! editorFormFilterAdminFormatSubmit()`, `Ckeditor5Hooks::editorPresave()`).
//!
//! The form is the filter module's ([`rupal_module_filter::format_form`]);
//! this module registers the subform's `#process` callback and the
//! form-level validate handler. A visible plugin settings form that is not
//! ported (alignment, language, style, media) answers 501.

use std::sync::{Arc, Mutex, OnceLock};

use rupal_config::schema::{SchemaRegistry, SiteServices};
use rupal_form::{BuildContext, FormCallbacks, FormContext, FormState};
use rupal_module_editor::EditorEntity;
use rupal_module_filter::TextFormat;
use rupal_module_filter::format_form::{
    CKEDITOR5_SETTINGS_FORM, CKEDITOR5_VALIDATE, FormatFormEnv,
};
use rupal_php_compat::{ArrayKey, PhpArray, Value};

use crate::definitions::{Ckeditor5PluginDefinition, definitions};
use crate::html_restrictions::HtmlRestrictions;
use crate::manager::{
    default_configuration, enabled_definitions_in, get_provided_elements, plugin_configuration,
};

/// The plugins whose settings forms are ported.
const PORTED: [&str; 6] = [
    "ckeditor5_heading",
    "ckeditor5_sourceEditing",
    "ckeditor5_list",
    "ckeditor5_codeBlock",
    "ckeditor5_image",
    "ckeditor5_imageResize",
];

fn t(s: &str) -> Value {
    rupal_form::php::t(s, &[])
}

fn el(pairs: &[(&str, Value)]) -> PhpArray {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    a
}

fn text(v: Option<&Value>) -> String {
    v.map(rupal_form::php::to_str).unwrap_or_default()
}

fn truthy(v: Option<&Value>) -> bool {
    v.is_some_and(|v| !rupal_render::markup::php_empty(v))
}

fn strings(v: Option<&Value>) -> Vec<String> {
    match v {
        Some(Value::Array(a)) => a.iter().map(|(_, v)| rupal_form::php::to_str(v)).collect(),
        _ => Vec::new(),
    }
}

fn arr(v: Option<&Value>) -> PhpArray {
    match v {
        Some(Value::Array(a)) => a.clone(),
        _ => PhpArray::new(),
    }
}

fn key_text(k: &ArrayKey) -> String {
    rupal_form::php::key_str(k)
}

/// The editor entity of an `editor.editor.*` config object (a new format's
/// editor has no `format` yet).
fn entity(editor: &PhpArray) -> EditorEntity {
    EditorEntity::from_config(editor).unwrap_or_else(|| EditorEntity {
        format: String::new(),
        editor: text(editor.get("editor")),
        settings: arr(editor.get("settings")),
        image_upload: arr(editor.get("image_upload")),
    })
}

/// The editor plus text format pair of the form
/// (`createEphemeralPairedEditor()`): the editor and its format's
/// `filters`.
#[derive(Debug, Clone)]
pub struct Pair {
    /// The editor.
    pub editor: EditorEntity,
    /// The text format's `filters` (`toArray()['filters']`).
    pub filters: PhpArray,
}

impl Pair {
    fn format(&self) -> TextFormat {
        let mut data = PhpArray::new();
        data.insert("filters", Value::Array(self.filters.clone()));
        TextFormat::from_config(&data)
    }
}

fn editor_error(e: &rupal_module_editor::EditorError) -> rupal_form::FormError {
    rupal_form::FormError::NotImplemented(e.to_string())
}

/// `getEventualEditorWithPrimedFilterFormat()`: the pair with the plugin
/// settings of the enabled plugins (and of the plugins enabled by their
/// configuration), and `filter_html`'s `allowed_html` generated from the
/// elements the enabled plugins provide.
///
/// # Errors
///
/// A plugin Rupal cannot evaluate.
pub fn eventual_pair(
    all: &[Ckeditor5PluginDefinition],
    editor: &EditorEntity,
    filters: &PhpArray,
) -> Result<Pair, rupal_module_editor::EditorError> {
    let mut pair = Pair {
        editor: editor.clone(),
        filters: filters.clone(),
    };
    let format = pair.format();
    let enabled = enabled_definitions_in(all, &pair.editor, &format, true)?;
    let keep: Vec<String> = enabled
        .iter()
        .map(|d| d.id.clone())
        .chain(
            all.iter()
                .filter(|d| {
                    d.conditions
                        .as_ref()
                        .is_some_and(|c| c.iter().any(|(k, _)| k == "requiresConfiguration"))
                })
                .map(|d| d.id.clone()),
        )
        .collect();
    let mut plugins = PhpArray::new();
    for (k, v) in arr(pair.editor.settings.get("plugins")).iter() {
        if keep.contains(&key_text(k)) {
            plugins.insert(k.clone(), v.clone());
        }
    }
    pair.editor
        .settings
        .insert("plugins", Value::Array(plugins));
    if format
        .filters
        .iter()
        .any(|f| f.id == "filter_html" && f.status)
    {
        let ids: Vec<String> = enabled.iter().map(|d| d.id.clone()).collect();
        let ids = (!ids.is_empty()).then_some(ids.as_slice());
        let provided = get_provided_elements(all, ids, Some((&pair.editor, true)), true, false)?;
        let mut filter_html = arr(pair.filters.get("filter_html"));
        let mut settings = arr(filter_html.get("settings"));
        settings.insert(
            "allowed_html",
            Value::str(&provided.to_filter_html_allowed_tags_string()),
        );
        filter_html.insert("settings", Value::Array(settings));
        pair.filters
            .insert("filter_html", Value::Array(filter_html));
    }
    Ok(pair)
}

/// `shouldHaveVisiblePluginSettingsForm()` of a configurable plugin for the
/// eventual pair.
fn visible(
    all: &[Ckeditor5PluginDefinition],
    enabled: &[Ckeditor5PluginDefinition],
    def: &Ckeditor5PluginDefinition,
    pair: &Pair,
) -> bool {
    if enabled.iter().any(|d| d.id == def.id) {
        return true;
    }
    let Some(conditions) = &def.conditions else {
        return false;
    };
    let get = |k: &str| conditions.iter().find(|(c, _)| c == k).map(|(_, v)| v);
    if let Some(item) = get("toolbarItem") {
        let item = text(Some(item));
        return crate::manager::toolbar_items(&pair.editor).contains(&item);
    }
    let mut conclusion = true;
    if let Some(filter) = get("filter") {
        let filter = text(Some(filter));
        conclusion = conclusion
            && pair
                .format()
                .filters
                .iter()
                .any(|f| f.id == filter && f.status);
    }
    if let Some(plugins) = get("plugins") {
        let required = strings(Some(plugins));
        conclusion = conclusion
            && required
                .iter()
                .filter(|p| all.iter().any(|d| d.id == **p))
                .all(|p| enabled.iter().any(|d| d.id == *p));
    }
    conclusion
}

/// The configurable plugins whose settings forms the pair shows, in
/// discovery order (`injectPluginSettingsForm()`).
///
/// # Errors
///
/// A plugin Rupal cannot evaluate.
pub fn visible_plugin_forms(
    all: &[Ckeditor5PluginDefinition],
    pair: &Pair,
) -> Result<Vec<Ckeditor5PluginDefinition>, rupal_module_editor::EditorError> {
    let enabled = enabled_definitions_in(all, &pair.editor, &pair.format(), true)?;
    Ok(all
        .iter()
        .filter(|d| default_configuration(&d.class).is_some() && visible(all, &enabled, d, pair))
        .cloned()
        .collect())
}

fn checkbox(title: Value, default: bool) -> Value {
    Value::Array(el(&[
        ("#type", Value::str("checkbox")),
        ("#title", title),
        ("#default_value", Value::Bool(default)),
    ]))
}

/// The settings form of one plugin (`buildConfigurationForm()`), with the
/// plugin's configuration (stored settings plus defaults).
fn plugin_form(def: &Ckeditor5PluginDefinition, editor: &EditorEntity) -> PhpArray {
    let config = plugin_configuration(def, editor);
    let mut form = PhpArray::new();
    match def.id.as_str() {
        "ckeditor5_heading" => {
            let enabled = strings(config.get("enabled_headings"));
            let mut headings = el(&[
                ("#type", Value::str("fieldset")),
                ("#title", t("Enabled Headings")),
                (
                    "#description",
                    t(
                        "These are the headings that will appear in the headings dropdown. If a heading is not chosen here, it does not necessarily mean the corresponding tag is disallowed in the text format.",
                    ),
                ),
            ]);
            for n in 1..=6 {
                let model = format!("heading{n}");
                headings.insert(
                    model.as_str(),
                    Value::Array(el(&[
                        ("#type", Value::str("checkbox")),
                        (
                            "#title",
                            rupal_form::php::t("Heading @n", &[("@n", Value::Int(n))]),
                        ),
                        ("#return_value", Value::str(&model)),
                        (
                            "#default_value",
                            if enabled.contains(&model) {
                                Value::str(&model)
                            } else {
                                Value::Int(0)
                            },
                        ),
                    ])),
                );
            }
            form.insert("enabled_headings", Value::Array(headings));
        }
        "ckeditor5_sourceEditing" => {
            form.insert(
                "allowed_tags",
                Value::Array(el(&[
                    ("#type", Value::str("textarea")),
                    ("#title", t("Manually editable HTML tags")),
                    (
                        "#default_value",
                        Value::str(&strings(config.get("allowed_tags")).join(" ")),
                    ),
                    (
                        "#description",
                        t("A list of HTML tags that can be used while editing source. It is only necessary to add tags that are not already supported by other enabled plugins."),
                    ),
                ])),
            );
        }
        "ckeditor5_list" => {
            let props = arr(config.get("properties"));
            form.insert(
                "reversed",
                checkbox(t("Allow reverse list"), truthy(props.get("reversed"))),
            );
            form.insert(
                "startIndex",
                checkbox(t("Allow start index"), truthy(props.get("startIndex"))),
            );
            form.insert(
                "multiBlock",
                checkbox(
                    t("Allow non-text content in list items"),
                    truthy(config.get("multiBlock")),
                ),
            );
            form.insert(
                "styles",
                checkbox(t("Allow list style types"), truthy(props.get("styles"))),
            );
        }
        "ckeditor5_codeBlock" => {
            let mut lines = String::new();
            if let Some(Value::Array(l)) = config.get("languages") {
                for (_, v) in l.iter() {
                    let v = arr(Some(v));
                    lines.push_str(&format!(
                        "{}|{}\n",
                        text(v.get("language")),
                        text(v.get("label"))
                    ));
                }
            }
            form.insert(
                "languages",
                Value::Array(el(&[
                    ("#type", Value::str("textarea")),
                    ("#title", t("Programming languages")),
                    ("#default_value", Value::str(&lines)),
                    (
                        "#description",
                        t("A list of programming languages that will be provided in the \"Code Block\" dropdown. Enter one value per line, in the format key|label. Example: php|PHP."),
                    ),
                ])),
            );
        }
        "ckeditor5_image" => {
            let upload = &editor.image_upload;
            form.insert(
                "status",
                checkbox(t("Enable image uploads"), truthy(upload.get("status"))),
            );
            let or = |k: &str, default: &str| match upload.get(k) {
                Some(v) if !matches!(v, Value::Null) => text(Some(v)),
                Some(_) => String::new(),
                None => default.to_owned(),
            };
            form.insert(
                "directory",
                Value::Array(el(&[
                    ("#type", Value::str("textfield")),
                    ("#title", t("Upload directory")),
                    ("#default_value", Value::str(&or("directory", "inline-images"))),
                    (
                        "#description",
                        t("A directory relative to Drupal's files directory where uploaded images will be stored."),
                    ),
                ])),
            );
            form.insert(
                "max_size",
                Value::Array(el(&[
                    ("#type", Value::str("textfield")),
                    ("#title", t("Maximum file size")),
                    ("#default_value", Value::str(&or("max_size", ""))),
                    ("#maxlength", Value::Int(20)),
                    ("#size", Value::Int(10)),
                ])),
            );
            let dims = arr(upload.get("max_dimensions"));
            let mut max = el(&[
                ("#type", Value::str("container")),
                ("#tree", Value::Bool(true)),
            ]);
            for (k, title) in [("width", "Maximum width"), ("height", "Maximum height")] {
                let v = dims.get(k).filter(|v| truthy(Some(v)));
                max.insert(
                    k,
                    Value::Array(el(&[
                        ("#type", Value::str("number")),
                        ("#title", t(title)),
                        ("#default_value", Value::str(&text(v))),
                        ("#min", Value::Int(1)),
                        ("#max", Value::Int(99999)),
                    ])),
                );
            }
            form.insert("max_dimensions", Value::Array(max));
        }
        "ckeditor5_imageResize" => {
            form.insert(
                "allow_resize",
                checkbox(
                    t("Enable image resizing"),
                    truthy(config.get("allow_resize")),
                ),
            );
        }
        _ => {}
    }
    form
}

/// The format's filters as the pair holds them: the stored filters with
/// the submitted `status`, `weight` and `settings` of the form
/// (`getSubmittedFilterFormat()`: `setFilterConfig()` of each submitted
/// filter; settings from the form stay uncast, so such a filter is kept).
#[must_use]
pub fn submitted_filters(
    stored_format: &PhpArray,
    modules: &[String],
    submitted: Option<&PhpArray>,
) -> PhpArray {
    let mut list = rupal_module_filter::format_form::instances(stored_format, modules);
    if let Some(submitted) = submitted {
        for i in &mut list {
            let Some(Value::Array(c)) = submitted.get(i.definition.id) else {
                continue;
            };
            if let Some(s) = c.get("status") {
                i.status = truthy(Some(s));
            }
            if let Some(w) = c.get("weight") {
                i.weight = rupal_typed_data::php::to_string(w)
                    .and_then(|w| w.trim().parse().ok())
                    .unwrap_or(i.weight);
            }
            if let Some(Value::Array(s)) = c.get("settings") {
                for (k, v) in s.iter() {
                    i.settings.insert(k.clone(), v.clone());
                }
                i.from_form = true;
            }
        }
    }
    rupal_module_filter::format_form::filters_to_save(&list).0
}

/// The `#process` callback of the `editor[settings]` container: the
/// toolbar items and the visible plugin settings forms of the stored editor
/// (`#ckeditor5_editor`) paired with the stored format (`#ckeditor5_format`,
/// the modules `#ckeditor5_modules`).
fn settings_form(
    mut element: PhpArray,
    _state: &mut FormState,
    _ctx: &mut BuildContext,
) -> rupal_form::Result<PhpArray> {
    let stored = arr(element.get("#ckeditor5_editor"));
    let format = arr(element.get("#ckeditor5_format"));
    let modules = strings(element.get("#ckeditor5_modules"));
    let editor = entity(&stored);
    let items = strings(arr(editor.settings.get("toolbar")).get("items"));
    let json = serde_json::to_string(&items).unwrap_or_else(|_| "[]".into());
    let mut toolbar = PhpArray::new();
    toolbar.insert(
        "items",
        Value::Array(el(&[
            ("#type", Value::str("textarea")),
            ("#title", t("Toolbar items")),
            ("#rows", Value::Int(1)),
            ("#default_value", Value::str(&json)),
            (
                "#description",
                t("The toolbar items as a JSON list (the toolbar editor needs JavaScript)."),
            ),
        ])),
    );
    element.insert("toolbar", Value::Array(toolbar));
    let all = definitions(&modules).map_err(rupal_form::FormError::Logic)?;
    let pair = eventual_pair(&all, &editor, &submitted_filters(&format, &modules, None))
        .map_err(|e| editor_error(&e))?;
    let mut plugins = PhpArray::new();
    for def in visible_plugin_forms(&all, &pair).map_err(|e| editor_error(&e))? {
        let mut details = el(&[
            ("#type", Value::str("details")),
            ("#title", Value::str(&def.label)),
            ("#open", Value::Bool(true)),
        ]);
        for (k, v) in plugin_form(&def, &editor).iter() {
            details.insert(k.clone(), v.clone());
        }
        plugins.insert(def.id.as_str(), Value::Array(details));
    }
    element.insert("plugins", Value::Array(plugins));
    Ok(element)
}

/// `validateConfigurationForm()` + `submitConfigurationForm()` of a plugin:
/// its configuration from the submitted values.
fn plugin_config(id: &str, values: &PhpArray) -> Option<PhpArray> {
    Some(match id {
        "ckeditor5_heading" => {
            let mut list = PhpArray::new();
            for (_, v) in arr(values.get("enabled_headings")).iter() {
                if !rupal_render::markup::php_empty(v) {
                    list.push(v.clone());
                }
            }
            el(&[("enabled_headings", Value::Array(list))])
        }
        "ckeditor5_sourceEditing" => {
            let mut list = PhpArray::new();
            for tag in HtmlRestrictions::from_string(&text(values.get("allowed_tags")))
                .to_ckeditor5_elements_array()
            {
                list.push(Value::str(&tag));
            }
            el(&[("allowed_tags", Value::Array(list))])
        }
        "ckeditor5_list" => {
            let flag = |k: &str| Value::Bool(truthy(values.get(k)));
            el(&[
                (
                    "properties",
                    Value::Array(el(&[
                        ("reversed", flag("reversed")),
                        ("startIndex", flag("startIndex")),
                        ("styles", flag("styles")),
                    ])),
                ),
                ("multiBlock", flag("multiBlock")),
            ])
        }
        "ckeditor5_codeBlock" => {
            let mut list = PhpArray::new();
            for line in text(values.get("languages")).split('\n') {
                if line.trim().is_empty() {
                    continue;
                }
                // `[$language, $label] = array_map('trim', explode('|', $line))`.
                let mut parts = line.split('|').map(str::trim);
                let language = parts.next().unwrap_or_default();
                let label = parts.next().map_or(Value::Null, Value::str);
                list.push(Value::Array(el(&[
                    ("label", label),
                    ("language", Value::str(language)),
                ])));
            }
            el(&[("languages", Value::Array(list))])
        }
        "ckeditor5_imageResize" => el(&[(
            "allow_resize",
            Value::Bool(truthy(values.get("allow_resize"))),
        )]),
        _ => return None,
    })
}

/// `Image::validateConfigurationForm()` + `submitConfigurationForm()`: the
/// image upload settings from the submitted values (`scheme` keeps the
/// stored or default scheme: one writable visible scheme has no radios).
fn image_upload_settings(values: &PhpArray, stored: &PhpArray, default_scheme: &str) -> PhpArray {
    let status = truthy(values.get("status"));
    if !status {
        return el(&[("status", Value::Bool(false))]);
    }
    let blank_null = |v: Option<&Value>| {
        let s = text(v);
        if s.trim().is_empty() {
            Value::Null
        } else {
            Value::str(&s)
        }
    };
    let int_null = |v: Option<&Value>| {
        let s = text(v);
        if s.trim().is_empty() {
            Value::Null
        } else {
            // PHP `(int)` of a string: the leading integer.
            let s = s.trim_start();
            let end = s
                .char_indices()
                .find(|(i, c)| !(c.is_ascii_digit() || (*i == 0 && (*c == '-' || *c == '+'))))
                .map_or(s.len(), |(i, _)| i);
            Value::Int(s[..end].parse().unwrap_or(0))
        }
    };
    let scheme = match stored.get("scheme") {
        Some(Value::String(s)) if !s.is_empty() => Value::String(s.clone()),
        _ => Value::str(default_scheme),
    };
    let dims = arr(values.get("max_dimensions"));
    el(&[
        ("status", Value::Bool(true)),
        ("scheme", scheme),
        ("directory", blank_null(values.get("directory"))),
        ("max_size", blank_null(values.get("max_size"))),
        (
            "max_dimensions",
            Value::Array(el(&[
                ("width", int_null(dims.get("width"))),
                ("height", int_null(dims.get("height"))),
            ])),
        ),
    ])
}

/// The result of the CKEditor 5 subform's validation.
#[derive(Debug, Clone, Default)]
pub struct Submitted {
    /// The form errors: (form element name, message HTML), in order.
    pub errors: Vec<(String, String)>,
    /// The editor config to save.
    pub editor: PhpArray,
    /// The `allowed_html` of `filter_html` that the save stores (`None`:
    /// the form has no `filter_html` settings).
    pub allowed_html: Option<String>,
}

/// The inputs of [`submit`].
#[derive(Debug, Clone, Copy)]
pub struct SubmitInput<'a> {
    /// The stored `editor.editor.<format>`.
    pub stored_editor: &'a PhpArray,
    /// The stored `filter.format.<format>`.
    pub stored_format: &'a PhpArray,
    /// The enabled modules (module list order).
    pub modules: &'a [String],
    /// `system.file:default_scheme`.
    pub default_scheme: &'a str,
    /// The submitted `editor[settings][toolbar][items]` (JSON).
    pub toolbar: &'a str,
    /// The submitted `editor[settings][plugins]` values.
    pub plugins: &'a PhpArray,
    /// The submitted `filters` values (`None`: none).
    pub filters: Option<&'a PhpArray>,
}

/// `CKEditor5::validateConfigurationForm()` and the save's values: the
/// plugin settings, the eventual pair and its violations, the editor and
/// `allowed_html` to store.
///
/// # Errors
///
/// A plugin whose settings form or behavior Rupal does not port; a
/// validation exception.
pub fn submit(
    input: SubmitInput<'_>,
    registry: &SchemaRegistry,
    services: &dyn rupal_config::schema::ValidationServices,
) -> rupal_form::Result<Submitted> {
    let not_ported = |what: &str| rupal_form::FormError::NotImplemented(what.to_owned());
    let mut out = Submitted::default();
    let items: Option<Vec<serde_json::Value>> = serde_json::from_str(input.toolbar).ok();
    let Some(items) = items.filter(|i| !i.is_empty()) else {
        out.errors.push((
            "editor][settings][toolbar][items".into(),
            text(Some(&t("Invalid toolbar value."))),
        ));
        return Ok(out);
    };
    let mut item_values = PhpArray::new();
    for i in &items {
        item_values.push(match i {
            serde_json::Value::String(s) => Value::str(s),
            serde_json::Value::Number(n) => n.as_i64().map_or(Value::Null, Value::Int),
            serde_json::Value::Bool(b) => Value::Bool(*b),
            _ => Value::Null,
        });
    }
    let all = definitions(input.modules).map_err(rupal_form::FormError::Logic)?;
    let stored = entity(input.stored_editor);
    let filters = submitted_filters(input.stored_format, input.modules, input.filters);
    // The submitted toolbar, for the visibility of the plugin forms.
    let mut settings = stored.settings.clone();
    let mut toolbar = arr(settings.get("toolbar"));
    toolbar.insert("items", Value::Array(item_values));
    settings.insert("toolbar", Value::Array(toolbar));
    let mut submitted_editor = stored.clone();
    submitted_editor.settings = settings.clone();
    let for_visibility =
        eventual_pair(&all, &submitted_editor, &filters).map_err(|e| editor_error(&e))?;
    let visible_ids: Vec<String> = visible_plugin_forms(&all, &for_visibility)
        .map_err(|e| editor_error(&e))?
        .into_iter()
        .map(|d| d.id)
        .collect();
    let mut plugins = PhpArray::new();
    let mut image_upload = stored.image_upload.clone();
    for def in all.iter() {
        let Some(defaults) = default_configuration(&def.class) else {
            continue;
        };
        let out_of_band = defaults.is_empty();
        if let Some(Value::Array(values)) = input.plugins.get(def.id.as_str()) {
            if !PORTED.contains(&def.id.as_str()) {
                return Err(not_ported(&format!(
                    "the settings form of the CKEditor 5 plugin {}",
                    def.id
                )));
            }
            if def.id == "ckeditor5_image" {
                image_upload =
                    image_upload_settings(values, &stored.image_upload, input.default_scheme);
            } else if let Some(config) = plugin_config(&def.id, values) {
                plugins.insert(def.id.as_str(), Value::Array(config));
            }
        } else if visible_ids.contains(&def.id) && !out_of_band {
            plugins.insert(def.id.as_str(), Value::Array(defaults));
        }
    }
    // The schema's `orderby: key` of `plugins` (Config::save() casts).
    let mut sorted: Vec<(ArrayKey, Value)> = plugins
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    sorted.sort_by_key(|(k, _)| key_text(k));
    settings.insert("plugins", Value::Array(sorted.into_iter().collect()));
    let mut editor = stored.clone();
    editor.settings = settings.clone();
    editor.image_upload = image_upload.clone();
    let pair = eventual_pair(&all, &editor, &filters).map_err(|e| editor_error(&e))?;
    let violations =
        crate::validation::validate_pair(registry, services, &pair.editor, &pair.filters, true)
            .map_err(|e| {
                not_ported(&format!(
                    "the validation of the CKEditor 5 settings: {}",
                    e.0
                ))
            })?;
    for v in violations {
        let name = form_name(&v.property_path, input.plugins);
        if !out.errors.iter().any(|(n, _)| *n == name) {
            out.errors.push((name, v.message));
        }
    }
    // EditorHooks::editorFormFilterAdminFormatSubmit().
    let mut to_save = input.stored_editor.clone();
    to_save.insert("settings", Value::Array(settings.clone()));
    let status = matches!(image_upload.get("status"), Some(Value::Bool(true)))
        || truthy(image_upload.get("status"));
    to_save.insert(
        "image_upload",
        Value::Array(if status {
            image_upload
        } else {
            el(&[("status", Value::Bool(false))])
        }),
    );
    let mut format_data = input.stored_format.clone();
    format_data.insert("filters", Value::Array(pair.filters.clone()));
    let presaved = crate::presave::editor_pre_save(&to_save, Some(&format_data));
    // Config::save(): `castValue()` with the schema (mapping keys in schema
    // order, sequences sorted by their `orderby`).
    let name = format!("editor.editor.{}", text(input.stored_editor.get("format")));
    out.editor = match rupal_config::schema::cast_config(registry, &name, &Value::Array(presaved)) {
        Ok(Value::Array(cast)) => cast,
        Ok(_) | Err(_) => {
            return Err(not_ported("the schema cast of the editor's config"));
        }
    };
    // getGeneratedAllowedHtmlValue() and filterFormatEditFormSubmit().
    if input.filters.is_some_and(|f| f.contains_key("filter_html")) {
        let generated =
            text(arr(arr(pair.filters.get("filter_html")).get("settings")).get("allowed_html"));
        let manual = arr(settings.get("plugins"));
        out.allowed_html = Some(match manual.get("ckeditor5_sourceEditing") {
            Some(Value::Array(source))
                if matches!(source.get("allowed_tags"), Some(Value::Array(_))) =>
            {
                let tags = strings(source.get("allowed_tags")).concat();
                crate::validation::format_restrictions(&pair.format())
                    .merge(&HtmlRestrictions::from_string(&tags))
                    .to_filter_html_allowed_tags_string()
            }
            _ => generated,
        });
    }
    Ok(out)
}

/// `mapPairViolationPropertyPathsToFormNames()`: the form element of a
/// violation of the pair (`plugins`: the submitted plugin values, the
/// subform's structure).
fn form_name(path: &str, plugins: &PhpArray) -> String {
    if path.is_empty() {
        return "editor][editor".into();
    }
    if let Some(rest) = path.strip_prefix("filters.") {
        return format!("filters][{}][settings", rest.replace('.', "]["));
    }
    if let Some(rest) = path.strip_prefix("image_upload.") {
        return format!(
            "editor][settings][plugins][ckeditor5_image][{}",
            rest.replace('.', "][")
        );
    }
    // mapViolationPropertyPathsToFormNames(): the deepest existing element,
    // at least two parts (`toolbar.items`, `plugins.<id>`).
    let mut parts: Vec<&str> = path.split('.').skip(1).collect();
    let exists = |parts: &[&str]| match parts {
        ["toolbar", "items"] => true,
        ["plugins", id, rest @ ..] => {
            let mut cur = match plugins.get(*id) {
                Some(Value::Array(a)) => a.clone(),
                _ => return rest.is_empty(),
            };
            for (i, p) in rest.iter().enumerate() {
                match cur.get(*p) {
                    Some(Value::Array(a)) => cur = a.clone(),
                    Some(_) => return i + 1 == rest.len(),
                    None => return false,
                }
            }
            true
        }
        _ => false,
    };
    while parts.len() > 2 && !exists(&parts) {
        parts.pop();
    }
    format!("editor][settings][{}", parts.join("]["))
}

/// The schema registry of the installed extensions (cached per extension
/// list, like [`rupal_page::config_form`]).
fn registry(
    profile: Option<&str>,
    modules: &[String],
    themes: &[String],
) -> Result<Arc<SchemaRegistry>, String> {
    type Key = (Option<String>, Vec<String>, Vec<String>);
    type Cache = Mutex<Vec<(Key, Arc<SchemaRegistry>)>>;
    static CACHE: OnceLock<Cache> = OnceLock::new();
    let key: Key = (
        profile.map(str::to_owned),
        modules.to_vec(),
        themes.to_vec(),
    );
    let cache = CACHE.get_or_init(|| Mutex::new(Vec::new()));
    if let Ok(list) = cache.lock()
        && let Some((_, r)) = list.iter().find(|(k, _)| *k == key)
    {
        return Ok(Arc::clone(r));
    }
    let r =
        Arc::new(SchemaRegistry::installed(profile, modules, themes).map_err(|e| e.to_string())?);
    if let Ok(mut list) = cache.lock() {
        list.push((key, Arc::clone(&r)));
    }
    Ok(r)
}

/// The form-level validate handler: [`submit`] on the form values; the
/// errors, the `allowed_html` value and `ckeditor5_editor` (the editor the
/// save stores) in the form state.
fn validate<'a>(
    _form: &'a mut PhpArray,
    state: &'a mut FormState,
    ctx: &'a FormContext,
) -> rupal_form::builder::HandlerFuture<'a> {
    Box::pin(async move {
        let env = ctx
            .services
            .downcast_ref::<FormatFormEnv>()
            .ok_or_else(|| {
                rupal_form::FormError::Logic("CKEditor 5 settings: no services".into())
            })?;
        let page = &env.page;
        let values = arr(state.get_value_at(&[ArrayKey::str("editor"), ArrayKey::str("settings")]));
        let stored_format = page
            .config
            .get(&format!("filter.format.{}", env.format_id))
            .cloned()
            .unwrap_or_default();
        let filters = arr(state.get_value("filters"));
        let profile = page.config.string("core.extension", &["profile"]);
        let registry = registry(profile.as_deref(), &page.modules, &page.installed_themes)
            .map_err(rupal_form::FormError::Logic)?;
        let services = SiteServices {
            modules: page.modules.clone(),
            themes: page.installed_themes.clone(),
            profile,
            ..SiteServices::default()
        };
        let default_scheme = page
            .config
            .string("system.file", &["default_scheme"])
            .unwrap_or_else(|| "public".into());
        let submitted = submit(
            SubmitInput {
                stored_editor: &env.editor,
                stored_format: &stored_format,
                modules: &page.modules,
                default_scheme: &default_scheme,
                toolbar: &text(arr(values.get("toolbar")).get("items")),
                plugins: &arr(values.get("plugins")),
                filters: Some(&filters),
            },
            &registry,
            &services,
        )?;
        let failed = !submitted.errors.is_empty();
        for (name, message) in submitted.errors {
            state.set_error_by_name(&name, rupal_render::markup::markup_value(&message))?;
        }
        if failed {
            return Ok(());
        }
        if let Some(allowed) = submitted.allowed_html {
            state.set_value_at(
                &[
                    ArrayKey::str("filters"),
                    ArrayKey::str("filter_html"),
                    ArrayKey::str("settings"),
                    ArrayKey::str("allowed_html"),
                ],
                Value::str(&allowed),
            );
        }
        state.set("ckeditor5_editor", Value::Array(submitted.editor));
        Ok(())
    })
}

fn register(callbacks: &mut FormCallbacks) {
    callbacks.process(CKEDITOR5_SETTINGS_FORM, settings_form);
    callbacks.async_handler(CKEDITOR5_VALIDATE, validate);
}

inventory::submit! {
    rupal_page::form::FormCallbacksRegistration {
        module: "ckeditor5",
        register,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugin_values_become_config() {
        let mut headings = PhpArray::new();
        headings.insert("heading1", Value::Int(0));
        headings.insert("heading2", Value::str("heading2"));
        let mut values = PhpArray::new();
        values.insert("enabled_headings", Value::Array(headings));
        let c = plugin_config("ckeditor5_heading", &values).unwrap_or_default();
        assert_eq!(
            strings(c.get("enabled_headings")),
            vec!["heading2".to_owned()]
        );
        let mut values = PhpArray::new();
        values.insert("allowed_tags", Value::str("<h2 id> <a hreflang> <cite>"));
        let c = plugin_config("ckeditor5_sourceEditing", &values).unwrap_or_default();
        assert_eq!(
            strings(c.get("allowed_tags")),
            vec![
                "<a hreflang>".to_owned(),
                "<cite>".to_owned(),
                "<h2 id>".to_owned()
            ]
        );
    }

    #[test]
    fn violation_paths_map_to_form_names() {
        let mut source = PhpArray::new();
        source.insert("allowed_tags", Value::str("<cite>"));
        let mut plugins = PhpArray::new();
        plugins.insert("ckeditor5_sourceEditing", Value::Array(source));
        assert_eq!(form_name("", &plugins), "editor][editor");
        assert_eq!(
            form_name("filters.filter_html", &plugins),
            "filters][filter_html][settings"
        );
        assert_eq!(
            form_name("settings.toolbar.items.15", &plugins),
            "editor][settings][toolbar][items"
        );
        assert_eq!(
            form_name(
                "settings.plugins.ckeditor5_sourceEditing.allowed_tags.3",
                &plugins
            ),
            "editor][settings][plugins][ckeditor5_sourceEditing][allowed_tags"
        );
        assert_eq!(
            form_name("image_upload.max_size", &plugins),
            "editor][settings][plugins][ckeditor5_image][max_size"
        );
    }
}
