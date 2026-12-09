//! The text format forms: `FilterFormatAddForm` and
//! `FilterFormatEditForm` (`FilterFormatFormBase`: name, machine name, roles,
//! the enabled filters, their processing order and settings), with the
//! text editor select of `EditorHooks::formFilterFormatFormAlter()`, and
//! the enable/disable confirm forms (`FilterEnableForm`, `FilterDisableForm`
//! with `UserHooks::filterFormatDisable()` and
//! `EditorHooks::filterFormatPresave()`).
//!
//! The editor part lives here, not in modules/editor: the form only reads
//! `editor.editor.<format>` config. The CKEditor 5 settings subform
//! (`CKEditor5::buildConfigurationForm()`) is the ckeditor5
//! module's: it registers the `#process` callback
//! [`CKEDITOR5_SETTINGS_FORM`] of the `editor[settings]` container and the
//! validate handler [`CKEDITOR5_VALIDATE`] (the editor settings, the
//! generated `allowed_html`); the save stores the editor the handler put in
//! the form state (`EditorHooks::editorFormFilterAdminFormatSubmit()`).
//! "Configure" with an editor selected answers 501.

use std::collections::BTreeMap;
use std::sync::Arc;

use async_trait::async_trait;
use rupal_form::php::{key_str, t, to_str};
use rupal_form::{FormContext, FormError, FormInterface, FormState};
use rupal_page::admin_list::{self, arr, list, text};
use rupal_page::controller::{ControllerRequest, ControllerResponse};
use rupal_page::{PageContext, PageError};
use rupal_php_compat::{ArrayKey, PhpArray, Value};

use crate::admin::FILTERS;

/// The `#process` callback of the CKEditor 5 settings subform (registered
/// by the ckeditor5 module).
pub const CKEDITOR5_SETTINGS_FORM: &str =
    "Drupal\\ckeditor5\\Plugin\\Editor\\CKEditor5::buildConfigurationForm";

/// The validate handler of the CKEditor 5 settings subform (registered by
/// the ckeditor5 module): `CKEditor5::validateConfigurationForm()`.
pub const CKEDITOR5_VALIDATE: &str =
    "Drupal\\ckeditor5\\Plugin\\Editor\\CKEditor5::validateConfigurationForm";

/// The services of the format form's editor handlers
/// (`FormContext::services`).
#[derive(Debug, Clone)]
pub struct FormatFormEnv {
    /// The page facts (config, modules) of the request.
    pub page: PageContext,
    /// The stored editor (`editor.editor.<format>`).
    pub editor: PhpArray,
    /// The format's ID.
    pub format_id: String,
}

/// The `#machine_name['exists']` callback name.
const EXISTS: &str = "Drupal\\filter\\FilterFormatFormBase::exists";
/// The collection route.
const OVERVIEW: &str = "filter.admin_overview";

/// A filter plugin definition (`#[Filter]`): provider, default weight and
/// settings.
#[derive(Debug, Clone)]
pub struct FilterDefinition {
    /// The plugin ID.
    pub id: &'static str,
    /// The title.
    pub title: &'static str,
    /// The description.
    pub description: &'static str,
    /// The provider module.
    pub provider: &'static str,
    /// `weight`.
    pub weight: i64,
}

impl FilterDefinition {
    /// The definition's `settings`.
    #[must_use]
    pub fn settings(&self) -> PhpArray {
        match self.id {
            "filter_html" => arr(&[
                (
                    "allowed_html",
                    Value::str(
                        "<a href hreflang> <blockquote cite> <cite> <code> <dd> <dl> <dt> <em> <h2 id='jump-*'> <h3 id> <h4 id> <h5 id> <h6 id> <li> <ol start type='1 A I'> <strong> <ul type>",
                    ),
                ),
                ("filter_html_help", Value::Bool(true)),
                ("filter_html_nofollow", Value::Bool(false)),
            ]),
            "filter_url" => arr(&[("filter_url_length", Value::Int(72))]),
            "media_embed" => arr(&[
                ("default_view_mode", Value::str("default")),
                ("allowed_view_modes", Value::Array(PhpArray::new())),
                ("allowed_media_types", Value::Array(PhpArray::new())),
            ]),
            _ => PhpArray::new(),
        }
    }
}

/// The filter plugins of the core modules (provider, weight).
const PLUGINS: &[(&str, &str, i64)] = &[
    ("entity_links", "filter", 0),
    ("filter_align", "filter", 0),
    ("filter_autop", "filter", 0),
    ("filter_caption", "filter", 0),
    ("filter_html", "filter", -10),
    ("filter_htmlcorrector", "filter", 10),
    ("filter_html_escape", "filter", -10),
    ("filter_html_image_secure", "filter", 9),
    ("filter_image_lazy_load", "filter", 15),
    ("filter_null", "filter", -10),
    ("filter_url", "filter", 0),
    ("editor_file_reference", "editor", 0),
    ("media_embed", "media", 100),
];

/// The filter plugin definitions of the enabled modules.
#[must_use]
pub fn definitions(modules: &[String]) -> Vec<FilterDefinition> {
    PLUGINS
        .iter()
        .filter(|(_, provider, _)| modules.iter().any(|m| m == provider))
        .map(|(id, provider, weight)| {
            let (_, title, description) = FILTERS
                .iter()
                .find(|f| f.0 == *id)
                .copied()
                .unwrap_or((id, id, ""));
            FilterDefinition {
                id,
                title,
                description,
                provider,
                weight: *weight,
            }
        })
        .collect()
}

/// One filter instance of a format: the definition merged with the
/// format's configuration (`FilterPluginCollection::initializePlugin()`).
#[derive(Debug, Clone)]
pub struct FilterInstance {
    /// The definition.
    pub definition: FilterDefinition,
    /// `status`.
    pub status: bool,
    /// `weight`.
    pub weight: i64,
    /// `settings`.
    pub settings: PhpArray,
    /// The settings came from the filter's settings form: PHP compares them
    /// uncast (a checkbox is `1`, a number field a string) with the
    /// definition's booleans and integers, so they never equal the defaults
    /// and the filter is kept (`FilterPluginCollection::getConfiguration()`).
    pub from_form: bool,
}

impl FilterInstance {
    /// `FilterBase::getConfiguration()`.
    #[must_use]
    pub fn configuration(&self) -> PhpArray {
        arr(&[
            ("id", Value::str(self.definition.id)),
            ("provider", Value::str(self.definition.provider)),
            ("status", Value::Bool(self.status)),
            ("weight", Value::Int(self.weight)),
            ("settings", Value::Array(self.settings.clone())),
        ])
    }

    /// `FilterBase::defaultConfiguration()` with the ID.
    #[must_use]
    pub fn default_configuration(&self) -> PhpArray {
        arr(&[
            ("id", Value::str(self.definition.id)),
            ("provider", Value::str(self.definition.provider)),
            ("status", Value::Bool(false)),
            ("weight", Value::Int(self.definition.weight)),
            ("settings", Value::Array(self.definition.settings())),
        ])
    }
}

/// `NestedArray::mergeDeep()` of two settings arrays (string keys replace,
/// integer keys append).
fn merge_deep(base: &PhpArray, over: &PhpArray) -> PhpArray {
    let mut out = base.clone();
    for (k, v) in over.iter() {
        match (k, out.get(k.clone()), v) {
            (ArrayKey::Int(_), _, _) => {
                out.push(v.clone());
            }
            (_, Some(Value::Array(a)), Value::Array(b)) => {
                let merged = merge_deep(a, b);
                out.insert(k.clone(), Value::Array(merged));
            }
            _ => out.insert(k.clone(), v.clone()),
        }
    }
    out
}

/// PHP `(bool)` of a config or form value.
fn truthy(v: Option<&Value>) -> bool {
    admin_list::truthy(v)
}

/// PHP `(int)` of a config or form value.
fn int(v: Option<&Value>) -> i64 {
    match v {
        Some(Value::Int(i)) => *i,
        Some(Value::Bool(b)) => i64::from(*b),
        Some(Value::Float(f)) => format!("{}", f.trunc()).parse().unwrap_or(0),
        Some(other) => {
            let s = to_str(other);
            let s = s.trim();
            let end = s
                .char_indices()
                .find(|(i, c)| !(c.is_ascii_digit() || (*i == 0 && (*c == '-' || *c == '+'))))
                .map_or(s.len(), |(i, _)| i);
            s[..end].parse().unwrap_or(0)
        }
        None => 0,
    }
}

/// `FilterFormat::filters()`: every available filter (the null filter left
/// out, as the form removes it), in `FilterPluginCollection::sortHelper()`
/// order: enabled first, then weight, provider and plugin ID.
#[must_use]
pub fn instances(format: &PhpArray, modules: &[String]) -> Vec<FilterInstance> {
    let configured = format
        .get("filters")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut out: Vec<FilterInstance> = definitions(modules)
        .into_iter()
        .filter(|d| d.id != "filter_null")
        .map(|d| {
            let c = configured
                .get(d.id)
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let settings = match c.get("settings") {
                Some(Value::Array(s)) => merge_deep(&d.settings(), s),
                _ => d.settings(),
            };
            FilterInstance {
                status: c.get("status").is_some_and(|s| truthy(Some(s))),
                weight: c.get("weight").map_or(d.weight, |w| int(Some(w))),
                settings,
                from_form: false,
                definition: d,
            }
        })
        .collect();
    out.sort_by(|a, b| {
        b.status
            .cmp(&a.status)
            .then(a.weight.cmp(&b.weight))
            .then_with(|| {
                rupal_config::entity::strnatcasecmp(
                    a.definition.provider.as_bytes(),
                    b.definition.provider.as_bytes(),
                )
            })
            .then_with(|| {
                rupal_config::entity::strnatcasecmp(
                    a.definition.id.as_bytes(),
                    b.definition.id.as_bytes(),
                )
            })
    });
    out
}

/// `FilterHtml::sortAllowedHtmlTags()` after the whitespace normalization of
/// `FilterHtml::setConfiguration()`.
#[must_use]
pub fn sort_allowed_html(html: &str) -> String {
    let normalized = html.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut tags: Vec<&str> = Vec::new();
    let mut rest = normalized.as_str();
    while let Some(start) = rest.find('<') {
        let after = &rest[start + 1..];
        let Some(end) = after.find('>') else { break };
        if end == 0 {
            // `<>` does not match `<[^>]+>`.
            rest = &after[1..];
            continue;
        }
        tags.push(&rest[start..start + end + 2]);
        rest = &after[end + 1..];
    }
    tags.sort_unstable();
    tags.join(" ")
}

/// The settings of a filter from the form values, cast by the config
/// schema (`filter_settings.<id>`).
fn settings_from_values(id: &str, values: &PhpArray, current: &PhpArray) -> PhpArray {
    let mut out = current.clone();
    for (k, v) in values.iter() {
        out.insert(k.clone(), v.clone());
    }
    match id {
        "filter_html" => {
            let allowed = sort_allowed_html(&text(out.get("allowed_html")));
            out.insert("allowed_html", Value::str(&allowed));
            for key in ["filter_html_help", "filter_html_nofollow"] {
                let b = truthy(out.get(key));
                out.insert(key, Value::Bool(b));
            }
        }
        "filter_url" => {
            let n = int(out.get("filter_url_length"));
            out.insert("filter_url_length", Value::Int(n));
        }
        // MediaEmbed::validateOptions(): `array_filter()` of the checkboxes.
        "media_embed" => {
            for key in ["allowed_media_types", "allowed_view_modes"] {
                let mut kept = PhpArray::new();
                if let Some(Value::Array(a)) = out.get(key) {
                    for (k, v) in a.iter() {
                        if truthy(Some(v)) {
                            kept.insert(k.clone(), Value::str(&text(Some(v))));
                        }
                    }
                }
                out.insert(key, Value::Array(kept));
            }
            let mode = text(out.get("default_view_mode"));
            out.insert("default_view_mode", Value::str(&mode));
        }
        _ => {}
    }
    out
}

/// The label of a filter (`$form['filters']['order'][$id]['filter']['#markup']`).
fn filter_label(id: &str) -> String {
    FILTERS
        .iter()
        .find(|f| f.0 == id)
        .map_or_else(|| id.to_owned(), |f| to_str(&t(f.1, &[])))
}

/// The attribute names of `<tag ...>` in an `allowed_html` value (`None`:
/// the tag is not allowed).
fn allowed_attributes(allowed_html: &str, tag: &str) -> Option<Vec<String>> {
    let open = format!("<{tag}");
    let mut rest = allowed_html;
    while let Some(pos) = rest.find(&open) {
        let after = &rest[pos + open.len()..];
        let end = after.find('>')?;
        let inner = &after[..end];
        if inner.is_empty() || inner.starts_with(char::is_whitespace) {
            let mut names = Vec::new();
            let mut chars = inner.trim();
            while !chars.is_empty() {
                let name_end = chars
                    .find(|c: char| c == '=' || c.is_whitespace())
                    .unwrap_or(chars.len());
                names.push(chars[..name_end].to_owned());
                chars = chars[name_end..].trim_start();
                if let Some(v) = chars.strip_prefix('=') {
                    let v = v.trim_start();
                    let skip = match v.chars().next() {
                        Some(q @ ('\'' | '"')) => v[1..].find(q).map_or(v.len(), |i| i + 2),
                        _ => v.find(char::is_whitespace).unwrap_or(v.len()),
                    };
                    chars = v[skip..].trim_start();
                }
            }
            return Some(names);
        }
        rest = after;
    }
    None
}

/// `MediaHooks::formatEditFormValidate()`: `<drupal-media>` with its two
/// attributes among the allowed HTML tags, and the media embed filter after
/// the align, caption and secure image filters.
fn media_embed_validate(state: &mut FormState) -> rupal_form::Result<()> {
    let filters = state
        .get_value("filters")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let get = |id: &str, key: &str| {
        filters
            .get(id)
            .and_then(Value::as_array)
            .and_then(|f| f.get(key))
            .cloned()
    };
    if !truthy(get("media_embed", "status").as_ref()) {
        return Ok(());
    }
    let media_label = filter_label("media_embed");
    let allowed_html = get("filter_html", "settings")
        .as_ref()
        .and_then(Value::as_array)
        .map(|s| text(s.get("allowed_html")))
        .unwrap_or_default();
    if truthy(get("filter_html", "status").as_ref()) && !allowed_html.is_empty() {
        let name = "filters][filter_html][settings][allowed_html";
        match allowed_attributes(&allowed_html, "drupal-media") {
            None => state.set_error_by_name(
                name,
                t(
                    "The %media-embed-filter-label filter requires <code>&lt;drupal-media&gt;</code> among the allowed HTML tags.",
                    &[("%media-embed-filter-label", Value::str(&media_label))],
                ),
            )?,
            Some(attributes) => {
                let missing: Vec<&str> = ["data-entity-type", "data-entity-uuid"]
                    .into_iter()
                    .filter(|a| !attributes.iter().any(|x| x == a))
                    .collect();
                if !missing.is_empty() {
                    state.set_error_by_name(
                        name,
                        t(
                            "The <code>&lt;drupal-media&gt;</code> tag in the allowed HTML tags is missing the following attributes: <code>%list</code>.",
                            &[("%list", Value::str(&missing.join(", ")))],
                        ),
                    )?;
                }
            }
        }
    }
    let weight = |id: &str| get(id, "weight").map(|w| int(Some(&w)));
    let media_weight = weight("media_embed").unwrap_or(0);
    let errors: Vec<String> = ["filter_align", "filter_caption", "filter_html_image_secure"]
        .into_iter()
        .filter(|id| truthy(get(id, "status").as_ref()))
        .filter(|id| weight(id).is_some_and(|w| w >= media_weight))
        .map(filter_label)
        .collect();
    if !errors.is_empty() {
        #[allow(clippy::cast_precision_loss)]
        let message = rupal_string_translation::format_plural(
            errors.len() as f64,
            "The %media-embed-filter-label filter needs to be placed after the %filter filter.",
            "The %media-embed-filter-label filter needs to be placed after the following filters: %filters.",
            "",
            None,
        );
        state.set_error_by_name(
            "filters",
            Value::str(&rupal_form::php::format(
                &message,
                &[
                    ("%media-embed-filter-label", Value::str(&media_label)),
                    ("%filter", Value::str(&errors[0])),
                    ("%filters", Value::str(&errors.join(", "))),
                ],
            )),
        )?;
    }
    Ok(())
}

/// `MediaEmbed::calculateDependencies()` of a saved `media_embed`
/// configuration: `core.entity_view_mode.media.<mode>` of each allowed view
/// mode and the default one that exists, sorted.
fn media_embed_dependencies(configuration: &PhpArray, m: &MediaEmbedOptions) -> Vec<String> {
    let settings = configuration
        .get("settings")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut modes: Vec<String> = match settings.get("allowed_view_modes") {
        Some(Value::Array(a)) => a.iter().map(|(_, v)| text(Some(v))).collect(),
        _ => Vec::new(),
    };
    modes.push(text(settings.get("default_view_mode")));
    let mut out: Vec<String> = modes
        .into_iter()
        .filter(|mode| mode != "default" && m.view_modes.iter().any(|(id, _)| id == mode))
        .map(|mode| format!("core.entity_view_mode.media.{mode}"))
        .collect();
    out.sort();
    out.dedup();
    out
}

/// `MediaEmbed::settingsForm()`.
fn media_embed_settings_form(s: &PhpArray, m: &MediaEmbedOptions) -> PhpArray {
    let options = |list: &[(String, String)]| {
        let mut o = PhpArray::new();
        for (k, v) in list {
            o.insert(k.as_str(), Value::str(v));
        }
        Value::Array(o)
    };
    let defaults = |key: &str| {
        let mut d = PhpArray::new();
        if let Some(Value::Array(a)) = s.get(key) {
            for (_, v) in a.iter() {
                d.push(Value::str(&text(Some(v))));
            }
        }
        Value::Array(d)
    };
    arr(&[
        (
            "default_view_mode",
            Value::Array(arr(&[
                ("#type", Value::str("select")),
                ("#options", options(&m.view_modes)),
                ("#title", t("Default view mode", &[])),
                (
                    "#default_value",
                    Value::str(&text(s.get("default_view_mode"))),
                ),
                (
                    "#description",
                    t(
                        "The view mode that an embedded media item should be displayed in by default. This can be overridden using the <code>data-view-mode</code> attribute.",
                        &[],
                    ),
                ),
            ])),
        ),
        (
            "allowed_media_types",
            Value::Array(arr(&[
                (
                    "#title",
                    t("Media types selectable in the Media Library", &[]),
                ),
                ("#type", Value::str("checkboxes")),
                ("#options", options(&m.media_types)),
                ("#default_value", defaults("allowed_media_types")),
                (
                    "#description",
                    t("If none are selected, all will be allowed.", &[]),
                ),
            ])),
        ),
        (
            "allowed_view_modes",
            Value::Array(arr(&[
                (
                    "#title",
                    t("View modes selectable in the 'Edit media' dialog", &[]),
                ),
                ("#type", Value::str("checkboxes")),
                ("#options", options(&m.view_modes)),
                ("#default_value", defaults("allowed_view_modes")),
                (
                    "#description",
                    t(
                        "If two or more view modes are selected, users will be able to update the view mode that an embedded media item should be displayed in after it has been embedded.  If less than two view modes are selected, media will be embedded using the default view mode and no view mode options will appear after a media item has been embedded.",
                        &[],
                    ),
                ),
            ])),
        ),
    ])
}

/// `FilterFormat::preSave()` and `calculateDependencies()` on the submitted
/// filter configurations: `FilterPluginCollection::getConfiguration()`
/// without the filters that equal their defaults, sorted by ID; the module
/// dependencies of the configured filters' providers.
#[must_use]
pub fn filters_to_save(instances: &[FilterInstance]) -> (PhpArray, Vec<String>) {
    let mut kept: BTreeMap<&str, PhpArray> = BTreeMap::new();
    let mut modules: Vec<String> = Vec::new();
    for i in instances {
        let c = i.configuration();
        if !i.from_form && c == i.default_configuration() {
            continue;
        }
        if i.definition.provider != "filter" {
            modules.push(i.definition.provider.to_owned());
        }
        kept.insert(i.definition.id, c);
    }
    let mut filters = PhpArray::new();
    for (id, c) in kept {
        filters.insert(id, Value::Array(c));
    }
    modules.sort();
    modules.dedup();
    (filters, modules)
}

/// The editor plugin options (`EditorManager::listOptions()`).
fn editor_options(modules: &[String]) -> PhpArray {
    let mut o = PhpArray::new();
    if modules.iter().any(|m| m == "ckeditor5") {
        o.insert("ckeditor5", Value::str("CKEditor 5"));
    }
    o
}

/// `FilterFormatAddForm`/`FilterFormatEditForm`.
#[derive(Debug, Clone)]
pub struct FilterFormatForm {
    /// The format's values (empty for a new one).
    pub values: PhpArray,
    /// Whether the format is new.
    pub is_new: bool,
    /// `filter.settings:fallback_format`.
    pub fallback: String,
    /// The roles in sort order.
    pub roles: Vec<(String, PhpArray)>,
    /// The enabled modules.
    pub modules: Vec<String>,
    /// The format's editor (`editor.editor.<format>`), if any.
    pub editor: Option<PhpArray>,
    /// The site's default language (a new format's `langcode`).
    pub langcode: String,
    /// The options of the media embed filter's settings (media enabled).
    pub media: Option<MediaEmbedOptions>,
    /// The database.
    pub conn: Arc<rupal_database::Connection>,
}

/// The options of `MediaEmbed::settingsForm()`: `getViewModeOptions('media')`
/// and `getBundleLabels('media')`, (ID, label) in PHP's order.
#[derive(Debug, Clone, Default)]
pub struct MediaEmbedOptions {
    /// `default` first, then the media view modes in ID order.
    pub view_modes: Vec<(String, String)>,
    /// The media types in ID order.
    pub media_types: Vec<(String, String)>,
}

impl MediaEmbedOptions {
    /// The options of a site's config.
    #[must_use]
    pub fn of(config: &rupal_page::PageConfig) -> Self {
        let label_of = |prefix: &str| -> Vec<(String, String)> {
            let mut out: Vec<(String, String)> = config
                .with_prefix(prefix)
                .map(|(k, v)| {
                    (
                        k.trim_start_matches(prefix).to_owned(),
                        text(v.get("label")),
                    )
                })
                .collect();
            out.sort_by(|a, b| a.0.cmp(&b.0));
            out
        };
        let mut view_modes = vec![("default".to_owned(), text(Some(&t("Default", &[]))))];
        view_modes.extend(label_of("core.entity_view_mode.media."));
        Self {
            view_modes,
            media_types: label_of("media.type."),
        }
    }
}

impl FilterFormatForm {
    fn id(&self) -> String {
        text(self.values.get("format"))
    }

    fn is_fallback(&self) -> bool {
        !self.is_new && self.id() == self.fallback
    }

    fn editor_plugin(&self) -> String {
        self.editor
            .as_ref()
            .map(|e| text(e.get("editor")))
            .unwrap_or_default()
    }
}

#[async_trait]
impl FormInterface for FilterFormatForm {
    fn form_id(&self) -> String {
        if self.is_new {
            "filter_format_add_form".into()
        } else {
            "filter_format_edit_form".into()
        }
    }

    fn base_form_id(&self) -> Option<String> {
        Some("filter_format_form".into())
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let v = &self.values;
        if !self.is_new {
            form.insert("#title", Value::str(&text(v.get("name"))));
        }
        form.insert("#tree", Value::Bool(true));
        form.insert(
            "name",
            Value::Array(arr(&[
                ("#type", Value::str("textfield")),
                ("#title", t("Name", &[])),
                ("#default_value", Value::str(&text(v.get("name")))),
                ("#required", Value::Bool(true)),
                ("#weight", Value::Int(-30)),
            ])),
        );
        form.insert(
            "format",
            Value::Array(arr(&[
                ("#type", Value::str("machine_name")),
                ("#required", Value::Bool(true)),
                ("#default_value", Value::str(&self.id())),
                ("#maxlength", Value::Int(255)),
                (
                    "#machine_name",
                    Value::Array(arr(&[
                        ("exists", Value::str(EXISTS)),
                        ("source", list(&["name"])),
                    ])),
                ),
                ("#disabled", Value::Bool(!self.is_new)),
                ("#weight", Value::Int(-20)),
            ])),
        );
        let mut options = PhpArray::new();
        for (rid, r) in &self.roles {
            options.insert(
                rid.as_str(),
                Value::str(&rupal_component::html::escape(&text(r.get("label")))),
            );
        }
        let mut roles = arr(&[
            ("#type", Value::str("checkboxes")),
            ("#title", t("Roles", &[])),
            ("#options", Value::Array(options)),
            ("#disabled", Value::Bool(self.is_fallback())),
            ("#weight", Value::Int(-10)),
        ]);
        if self.is_fallback() {
            roles.insert(
                "#description",
                t(
                    "All roles for this text format must be enabled and cannot be changed.",
                    &[],
                ),
            );
        }
        if !self.is_new {
            let mut d = PhpArray::new();
            for (rid, _) in crate::admin::format_roles(&self.id(), &self.fallback, &self.roles) {
                d.push(Value::str(&rid));
            }
            roles.insert("#default_value", Value::Array(d));
        }
        form.insert("roles", Value::Array(roles));

        let mut status = arr(&[
            ("#type", Value::str("item")),
            ("#title", t("Enabled filters", &[])),
            ("#prefix", Value::str("<div id=\"filters-status-wrapper\">")),
            ("#suffix", Value::str("</div>")),
            ("#input", Value::Bool(false)),
        ]);
        let mut order = arr(&[
            ("#type", Value::str("table")),
            (
                "#attributes",
                Value::Array(arr(&[("id", Value::str("filter-order"))])),
            ),
            ("#title", t("Filter processing order", &[])),
            (
                "#tabledrag",
                Value::Array(arr(&[(
                    "0",
                    Value::Array(arr(&[
                        ("action", Value::str("order")),
                        ("relationship", Value::str("sibling")),
                        ("group", Value::str("filter-order-weight")),
                    ])),
                )])),
            ),
            ("#tree", Value::Bool(false)),
            ("#input", Value::Bool(false)),
            ("#theme_wrappers", list(&["form_element"])),
        ]);
        let mut settings = PhpArray::new();
        for i in instances(v, &self.modules) {
            let id = i.definition.id;
            let label = i.definition.title;
            let parents = |last: &str| list(&["filters", id, last]);
            status.insert(
                id,
                Value::Array(arr(&[
                    ("#type", Value::str("checkbox")),
                    ("#title", Value::str(label)),
                    ("#default_value", Value::Bool(i.status)),
                    ("#parents", parents("status")),
                    ("#description", Value::str(i.definition.description)),
                    ("#weight", Value::Int(i.weight)),
                ])),
            );
            order.insert(
                id,
                Value::Array(arr(&[
                    (
                        "#attributes",
                        Value::Array(arr(&[("class", list(&["draggable"]))])),
                    ),
                    ("#weight", Value::Int(i.weight)),
                    (
                        "filter",
                        Value::Array(arr(&[("#markup", Value::str(label))])),
                    ),
                    (
                        "weight",
                        Value::Array(arr(&[
                            ("#type", Value::str("weight")),
                            (
                                "#title",
                                t("Weight for @title", &[("@title", Value::str(label))]),
                            ),
                            ("#title_display", Value::str("invisible")),
                            ("#delta", Value::Int(50)),
                            ("#default_value", Value::Int(i.weight)),
                            ("#parents", parents("weight")),
                            (
                                "#attributes",
                                Value::Array(arr(&[("class", list(&["filter-order-weight"]))])),
                            ),
                        ])),
                    ),
                    (
                        "id",
                        Value::Array(arr(&[
                            ("#type", Value::str("value")),
                            ("#value", Value::str(id)),
                            ("#parents", parents("id")),
                        ])),
                    ),
                    (
                        "provider",
                        Value::Array(arr(&[
                            ("#type", Value::str("value")),
                            ("#value", Value::str(i.definition.provider)),
                            ("#parents", parents("provider")),
                        ])),
                    ),
                ])),
            );
            if let Some(mut s) =
                settings_form(&i, self.editor_plugin() == "ckeditor5", self.media.as_ref())
            {
                s.insert("#type", Value::str("details"));
                s.insert("#title", Value::str(label));
                s.insert("#open", Value::Bool(true));
                s.insert("#weight", Value::Int(i.weight));
                s.insert("#parents", parents("settings"));
                s.insert("#group", Value::str("filter_settings"));
                s.insert("#tree", Value::Bool(true));
                settings.insert(id, Value::Array(s));
            }
        }
        let mut filters = PhpArray::new();
        filters.insert("status", Value::Array(status));
        filters.insert("order", Value::Array(order));
        if !settings.is_empty() {
            filters.insert("settings", Value::Array(settings));
        }
        form.insert("filters", Value::Array(filters));
        form.insert(
            "filter_settings",
            Value::Array(arr(&[
                ("#type", Value::str("vertical_tabs")),
                ("#title", t("Filter settings", &[])),
            ])),
        );

        // EditorHooks::formFilterFormatFormAlter().
        let editors = editor_options(&self.modules);
        let mut select = arr(&[
            ("#type", Value::str("select")),
            ("#title", t("Text editor", &[])),
            ("#options", Value::Array(editors.clone())),
            ("#empty_option", t("None", &[])),
            ("#default_value", Value::str(&self.editor_plugin())),
            ("#weight", Value::Int(-10)),
        ]);
        if editors.is_empty() {
            select.insert("#disabled", Value::Bool(true));
            select.insert(
                "#description",
                t(
                    "This option is disabled because no modules that provide a text editor are currently enabled.",
                    &[],
                ),
            );
        }
        let mut editor = arr(&[("#weight", Value::Int(-9))]);
        editor.insert("editor", Value::Array(select));
        editor.insert(
            "configure",
            Value::Array(arr(&[
                ("#type", Value::str("submit")),
                ("#name", Value::str("editor_configure")),
                ("#value", t("Configure", &[])),
                (
                    "#limit_validation_errors",
                    Value::Array(arr(&[("0", list(&["editor"]))])),
                ),
                ("#submit", list(&["::editorConfigure"])),
                ("#weight", Value::Int(-10)),
                (
                    "#attributes",
                    Value::Array(arr(&[("class", list(&["js-hide"]))])),
                ),
            ])),
        );
        let mut editor_settings = arr(&[
            ("#tree", Value::Bool(true)),
            ("#weight", Value::Int(-8)),
            ("#type", Value::str("container")),
            ("#id", Value::str("editor-settings-wrapper")),
        ]);
        if let Some(stored) = &self.editor
            && self.editor_plugin() == "ckeditor5"
            && self.modules.iter().any(|m| m == "ckeditor5")
        {
            editor_settings.insert("#ckeditor5_editor", Value::Array(stored.clone()));
            editor_settings.insert("#ckeditor5_format", Value::Array(self.values.clone()));
            let mut modules = PhpArray::new();
            for m in &self.modules {
                modules.push(Value::str(m));
            }
            editor_settings.insert("#ckeditor5_modules", Value::Array(modules));
            editor_settings.insert("#process", list(&[CKEDITOR5_SETTINGS_FORM]));
            // CKEditor5::validateConfigurationForm() runs before the form's
            // own validation (the builder adds `::validateForm`).
            form.insert("#validate", list(&[CKEDITOR5_VALIDATE]));
        }
        editor.insert("settings", Value::Array(editor_settings));
        form.insert("editor", Value::Array(editor));

        let mut actions = arr(&[("#type", Value::str("actions"))]);
        actions.insert(
            "submit",
            Value::Array(arr(&[
                ("#type", Value::str("submit")),
                ("#value", t("Save configuration", &[])),
                ("#button_type", Value::str("primary")),
                ("#submit", list(&["::submitForm", "::save"])),
            ])),
        );
        form.insert("actions", Value::Array(actions));
        Ok(form)
    }

    async fn validate_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let trigger = state
            .triggering_element
            .as_ref()
            .map(|e| text(e.get("#name")))
            .unwrap_or_default();
        let format = text(state.get_value("format")).trim().to_owned();
        let name = text(state.get_value("name")).trim().to_owned();
        state.set_value("format", Value::str(&format));
        state.set_value("name", Value::str(&name));
        if trigger != "editor_configure" {
            // FilterFormatFormBase::validateForm(): a unique name
            // (the config entity query compares case-insensitively).
            let others = admin_list::config_entities(&self.conn, "filter.format.")
                .await
                .map_err(|e| FormError::Database(e.to_string()))?;
            if others.iter().any(|(id, f)| {
                *id != format && text(f.get("name")).to_lowercase() == name.to_lowercase()
            }) {
                state.set_error_by_name(
                    "name",
                    t(
                        "Text format names must be unique. A format named %name already exists.",
                        &[("%name", Value::str(&name))],
                    ),
                )?;
            }
        }
        // EditorHooks::editorFormFilterAdminFormatValidate(): without JS the
        // "Configure" button is not pressed for a newly selected editor.
        if trigger != "editor_configure"
            && let Some(selected) =
                state.get_value_at(&[ArrayKey::str("editor"), ArrayKey::str("editor")])
            && !text(Some(selected)).is_empty()
            && self.editor.is_none()
        {
            state.set_error_by_name(
                "editor][editor",
                t("You must configure the selected text editor.", &[]),
            )?;
        }
        // MediaHooks::formatEditFormValidate() (not with CKEditor 5).
        let editor = text(state.get_value_at(&[ArrayKey::str("editor"), ArrayKey::str("editor")]));
        if self.media.is_some() && trigger == "op" && editor != "ckeditor5" {
            media_embed_validate(state)?;
        }
        Ok(())
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        Ok(())
    }

    async fn call_method(
        &self,
        method: &str,
        form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        match method {
            "submitForm" => Ok(()),
            "validateForm" => self.validate_form(form, state, ctx).await,
            "save" => self.save(state, ctx).await,
            // EditorHooks::editorFormFilterAdminFormatEditorConfigure().
            "editorConfigure" => {
                let selected =
                    text(state.get_value_at(&[ArrayKey::str("editor"), ArrayKey::str("editor")]));
                if !selected.is_empty() {
                    return Err(FormError::NotImplemented(
                        "the text editor settings (CKEditor5::buildConfigurationForm())".into(),
                    ));
                }
                state.rebuild = true;
                let _ = form;
                Ok(())
            }
            other => Err(FormError::UnknownCallback(format!("::{other}"))),
        }
    }
}

impl FilterFormatForm {
    /// `FilterFormatFormBase::submitForm()`, the add/edit form's message and
    /// `EditorHooks::editorFormFilterAdminFormatSubmit()`.
    async fn save(&self, state: &mut FormState, ctx: &FormContext) -> rupal_form::Result<()> {
        let db = |e: String| FormError::Database(e);
        let id = if self.is_new {
            text(state.get_value("format"))
        } else {
            self.id()
        };
        let name = text(state.get_value("name"));
        let submitted = state
            .get_value("filters")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        // A format with a text editor: the ckeditor5 module's validate
        // handler checked the subform, set the generated `allowed_html` and
        // put the editor to save into the form state.
        let editor_to_save = match (&self.editor, state.get("ckeditor5_editor")) {
            (None, _) => None,
            (Some(_), Some(Value::Array(e))) => Some(e.clone()),
            (Some(_), _) => {
                return Err(FormError::NotImplemented(
                    "saving a text format with a text editor other than CKEditor 5".into(),
                ));
            }
        };
        let mut list = instances(&self.values, &self.modules);
        for i in &mut list {
            let Some(Value::Array(c)) = submitted.get(i.definition.id) else {
                continue;
            };
            if let Some(s) = c.get("status") {
                i.status = truthy(Some(s));
            }
            if let Some(w) = c.get("weight") {
                i.weight = int(Some(w));
            }
            if let Some(Value::Array(s)) = c.get("settings") {
                i.settings = settings_from_values(i.definition.id, s, &i.settings);
                i.from_form = true;
            }
        }
        if editor_to_save.is_some() {
            // With CKEditor 5 PHP stores the disabled filters only when
            // their cast settings differ from the defaults (basic_html drops
            // filter_url, full_html keeps filter_html with its generated
            // empty `allowed_html`; observed, journey step_ckeditor5).
            for i in &mut list {
                i.from_form = false;
            }
        }
        let (filters, modules) = filters_to_save(&list);
        let mut values = self.values.clone();
        if self.is_new {
            values.insert("format", Value::str(&id));
            values.insert("weight", Value::Int(0));
        }
        values.insert("name", Value::str(name.trim()));
        values.insert("filters", Value::Array(filters.clone()));
        let mut deps = PhpArray::new();
        // MediaEmbed::calculateDependencies(): the media view modes of its
        // allowed and default view modes that exist.
        let config_deps = self
            .media
            .as_ref()
            .and_then(|m| {
                filters
                    .get("media_embed")
                    .and_then(Value::as_array)
                    .map(|c| media_embed_dependencies(c, m))
            })
            .unwrap_or_default();
        if !config_deps.is_empty() {
            deps.insert(
                "config",
                admin_list::list(&config_deps.iter().map(String::as_str).collect::<Vec<_>>()),
            );
        }
        if let Some(Value::Array(enforced)) = values
            .get("dependencies")
            .and_then(Value::as_array)
            .and_then(|d| d.get("enforced"))
        {
            deps.insert("enforced", Value::Array(enforced.clone()));
        }
        if !modules.is_empty() {
            let mut l = PhpArray::new();
            for m in &modules {
                l.push(Value::str(m));
            }
            deps.insert("module", Value::Array(l));
        }
        values.insert("dependencies", Value::Array(deps));
        let langcode = if self.is_new {
            self.langcode.clone()
        } else {
            text(values.get("langcode"))
        };
        rupal_page::config_entity::save(
            &self.conn,
            "filter_format",
            values,
            &langcode,
            self.is_new,
        )
        .await
        .map_err(db)?;
        // EditorHooks::editorFormFilterAdminFormatSubmit(): the editor is
        // saved after the format.
        if let Some(editor) = editor_to_save {
            let langcode = text(editor.get("langcode"));
            rupal_page::config_entity::save(&self.conn, "editor", editor, &langcode, false)
                .await
                .map_err(db)?;
        }
        // The roles: `Role::changePermissions()` and save of every role.
        if id != self.fallback {
            let permission = format!("use text format {id}");
            let roles = state
                .get_value("roles")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let defs = rupal_page::permissions::site_permission_defs(&self.conn, &self.modules)
                .await
                .map_err(db)?;
            for (rid, enabled) in roles.iter() {
                let rid = key_str(rid);
                let Some(mut role) =
                    admin_list::config_object(&self.conn, &format!("user.role.{rid}"))
                        .await
                        .map_err(|e| db(e.to_string()))?
                else {
                    continue;
                };
                let mut change = PhpArray::new();
                change.insert(permission.as_str(), Value::Bool(truthy(Some(enabled))));
                rupal_page::permissions::change_permissions(&mut role, &change);
                let langcode = text(role.get("langcode"));
                rupal_page::permissions::save_role(&self.conn, role, &defs, false, &langcode)
                    .await
                    .map_err(db)?;
            }
        }
        if self.is_new {
            ctx.messenger.add_message(
                t(
                    "Added text format %format.",
                    &[("%format", Value::str(name.trim()))],
                ),
                "status",
            );
            state.set_redirect(OVERVIEW, PhpArray::new());
        } else {
            ctx.messenger.add_message(
                t(
                    "The text format %format has been updated.",
                    &[("%format", Value::str(name.trim()))],
                ),
                "status",
            );
        }
        Ok(())
    }
}

/// `FilterInterface::settingsForm()` of the core filters with settings
/// (`FilterHtml`, `FilterUrl`); with CKEditor 5 the allowed tags are
/// read-only (`Ckeditor5Hooks::formFilterFormatFormAlter()`).
fn settings_form(
    i: &FilterInstance,
    ckeditor5: bool,
    media: Option<&MediaEmbedOptions>,
) -> Option<PhpArray> {
    let s = &i.settings;
    match i.definition.id {
        "media_embed" => media.map(|m| media_embed_settings_form(s, m)),
        "filter_html" => {
            let mut allowed = arr(&[
                ("#type", Value::str("textarea")),
                ("#title", t("Allowed HTML tags", &[])),
                ("#default_value", Value::str(&text(s.get("allowed_html")))),
                (
                    "#description",
                    t(
                        "A list of HTML tags that can be used. By default only the <em>lang</em> and <em>dir</em> attributes are allowed for all HTML tags. Each HTML tag may have attributes which are treated as allowed attribute names for that HTML tag. Each attribute may allow all values, or only allow specific values. Attribute names or values may be written as a prefix and wildcard like <em>jump-*</em>. JavaScript event attributes, JavaScript URLs, and CSS are always stripped.",
                        &[],
                    ),
                ),
            ]);
            if ckeditor5 {
                allowed.insert(
                    "#attributes",
                    Value::Array(arr(&[("readonly", Value::Bool(true))])),
                );
                allowed.insert(
                    "#wrapper_attributes",
                    Value::Array(arr(&[("class", list(&["form-disabled"]))])),
                );
                allowed.insert(
                    "#description",
                    t(
                        "With CKEditor 5 this is a\n          read-only field. The allowed HTML tags and attributes are determined\n          by the CKEditor 5 configuration. Manually removing tags would break\n          enabled functionality, and any manually added tags would be removed by\n          CKEditor 5 on render.",
                        &[],
                    ),
                );
            }
            Some(arr(&[
                ("allowed_html", Value::Array(allowed)),
                (
                    "filter_html_help",
                    Value::Array(arr(&[
                        ("#type", Value::str("checkbox")),
                        (
                            "#title",
                            t("Display basic HTML help in long filter tips", &[]),
                        ),
                        (
                            "#default_value",
                            Value::Bool(truthy(s.get("filter_html_help"))),
                        ),
                    ])),
                ),
                (
                    "filter_html_nofollow",
                    Value::Array(arr(&[
                        ("#type", Value::str("checkbox")),
                        ("#title", t("Add rel=\"nofollow\" to all links", &[])),
                        (
                            "#default_value",
                            Value::Bool(truthy(s.get("filter_html_nofollow"))),
                        ),
                    ])),
                ),
            ]))
        }
        "filter_url" => Some(arr(&[(
            "filter_url_length",
            Value::Array(arr(&[
                ("#type", Value::str("number")),
                ("#title", t("Maximum link text length", &[])),
                (
                    "#default_value",
                    Value::Int(int(s.get("filter_url_length"))),
                ),
                ("#min", Value::Int(1)),
                ("#field_suffix", t("characters", &[])),
                (
                    "#description",
                    t(
                        "URLs longer than this number of characters will be truncated to prevent long strings that break formatting. The link itself will be retained; just the text portion of the link will be truncated.",
                        &[],
                    ),
                ),
            ])),
        )])),
        _ => None,
    }
}

async fn load_editor(
    conn: &Arc<rupal_database::Connection>,
    id: &str,
) -> Result<Option<PhpArray>, PageError> {
    if id.is_empty() {
        return Ok(None);
    }
    admin_list::config_object(conn, &format!("editor.editor.{id}")).await
}

async fn form_page(
    ctx: &PageContext,
    request: &Arc<ControllerRequest>,
    is_new: bool,
) -> Result<ControllerResponse, PageError> {
    let conn = &request.services.conn;
    let values = if is_new {
        PhpArray::new()
    } else {
        let id = ctx
            .request
            .raw_parameter("filter_format")
            .ok_or(PageError::NotFound)?
            .to_owned();
        let format = admin_list::config_object(conn, &format!("filter.format.{id}"))
            .await?
            .ok_or(PageError::NotFound)?;
        // FilterFormatEditForm::form(): a disabled format is not found.
        if !truthy(format.get("status")) {
            return Err(PageError::NotFound);
        }
        format
    };
    let settings = admin_list::config_object(conn, "filter.settings")
        .await?
        .unwrap_or_default();
    let mut roles = admin_list::config_entities(conn, "user.role.").await?;
    admin_list::sort_config_entities(&mut roles, "label");
    let editor = load_editor(conn, &text(values.get("format"))).await?;
    let form = FilterFormatForm {
        values,
        is_new,
        fallback: text(settings.get("fallback_format")),
        roles,
        modules: ctx.modules.clone(),
        editor,
        media: ctx
            .modules
            .iter()
            .any(|m| m == "media")
            .then(|| MediaEmbedOptions::of(&ctx.config)),
        langcode: ctx
            .config
            .string("system.site", &["default_langcode"])
            .unwrap_or_else(|| "en".into()),
        conn: Arc::clone(conn),
    };
    let existing: Vec<String> = admin_list::config_entities(conn, "filter.format.")
        .await?
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    let mut fctx = rupal_page::form::form_context(ctx, request);
    let mut callbacks = (*fctx.callbacks).clone();
    callbacks.exists(EXISTS, move |v| existing.iter().any(|e| e == v));
    fctx.callbacks = Arc::new(callbacks);
    fctx.services = Arc::new(FormatFormEnv {
        page: ctx.clone(),
        editor: form.editor.clone().unwrap_or_default(),
        format_id: text(form.values.get("format")),
    });
    rupal_page::form::run_form(&form, fctx).await
}

rupal_page::request_controller!(
    /// `entity_form.filter_format.add` (`filter.format_add`).
    FilterFormatAddController,
    "entity_form.filter_format.add",
    |ctx, request| { form_page(ctx, request, true).await }
);

rupal_page::request_controller!(
    /// `entity_form.filter_format.edit` (`entity.filter_format.edit_form`).
    FilterFormatEditController,
    "entity_form.filter_format.edit",
    |ctx, request| { form_page(ctx, request, false).await }
);

/// `FilterEnableForm`/`FilterDisableForm`.
#[derive(Debug, Clone)]
pub struct FilterStatusForm {
    /// Enable (true) or disable.
    pub enable: bool,
    /// The format.
    pub values: PhpArray,
    /// The enabled modules.
    pub modules: Vec<String>,
    /// The database.
    pub conn: Arc<rupal_database::Connection>,
}

#[async_trait]
impl FormInterface for FilterStatusForm {
    fn form_id(&self) -> String {
        if self.enable {
            "filter_format_enable_form".into()
        } else {
            "filter_format_disable_form".into()
        }
    }

    fn base_form_id(&self) -> Option<String> {
        Some("filter_format_form".into())
    }

    async fn build_form(
        &self,
        form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let label = Value::str(&text(self.values.get("name")));
        let cancel = rupal_routing::Url::from_route(OVERVIEW, PhpArray::new(), PhpArray::new());
        let (question, button, description) = if self.enable {
            (
                t(
                    "Are you sure you want to enable the text format %format?",
                    &[("%format", label.clone())],
                ),
                t("Enable", &[]),
                t(
                    "This will make the %format format available.",
                    &[("%format", label)],
                ),
            )
        } else {
            (
                t(
                    "Are you sure you want to disable the text format %format?",
                    &[("%format", label.clone())],
                ),
                t("Disable", &[]),
                t(
                    "Any content saved with the %format text format will not be displayed on the site until it is resaved with an enabled text format.",
                    &[("%format", label)],
                ),
            )
        };
        let mut form = rupal_page::config_entity::confirm_form(form, question, button, &cancel);
        form.insert(
            "description",
            Value::Array(arr(&[("#markup", description)])),
        );
        Ok(form)
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let db = |e: String| FormError::Database(e);
        let id = text(self.values.get("format"));
        let name = text(self.values.get("name"));
        if !self.enable {
            // UserHooks::filterFormatDisable(): the permission leaves every
            // role that has it.
            let permission = format!("use text format {id}");
            let defs = rupal_page::permissions::site_permission_defs(&self.conn, &self.modules)
                .await
                .map_err(db)?;
            let mut roles = admin_list::config_entities(&self.conn, "user.role.")
                .await
                .map_err(|e| db(e.to_string()))?;
            roles.sort_by(|a, b| a.0.cmp(&b.0));
            for (_, mut role) in roles {
                let admin = truthy(role.get("is_admin"));
                let has = role
                    .get("permissions")
                    .and_then(Value::as_array)
                    .is_some_and(|p| p.iter().any(|(_, v)| to_str(v) == permission));
                if !(admin || has) {
                    continue;
                }
                let mut change = PhpArray::new();
                change.insert(permission.as_str(), Value::Bool(false));
                rupal_page::permissions::change_permissions(&mut role, &change);
                let langcode = text(role.get("langcode"));
                rupal_page::permissions::save_role(&self.conn, role, &defs, false, &langcode)
                    .await
                    .map_err(db)?;
            }
        }
        // EditorHooks::filterFormatPresave(): the editor follows the status.
        if let Some(mut editor) =
            admin_list::config_object(&self.conn, &format!("editor.editor.{id}"))
                .await
                .map_err(|e| db(e.to_string()))?
            && truthy(editor.get("status")) != self.enable
        {
            editor.insert("status", Value::Bool(self.enable));
            let langcode = text(editor.get("langcode"));
            rupal_page::config_entity::save(&self.conn, "editor", editor, &langcode, false)
                .await
                .map_err(db)?;
        }
        let mut values = self.values.clone();
        values.insert("status", Value::Bool(self.enable));
        let langcode = text(values.get("langcode"));
        rupal_page::config_entity::save(&self.conn, "filter_format", values, &langcode, false)
            .await
            .map_err(db)?;
        ctx.messenger.add_message(
            t(
                if self.enable {
                    "Enabled text format %format."
                } else {
                    "Disabled text format %format."
                },
                &[("%format", Value::str(&name))],
            ),
            "status",
        );
        state.set_redirect(OVERVIEW, PhpArray::new());
        Ok(())
    }
}

async fn status_page(
    ctx: &PageContext,
    request: &Arc<ControllerRequest>,
    enable: bool,
) -> Result<ControllerResponse, PageError> {
    let conn = &request.services.conn;
    let id = ctx
        .request
        .raw_parameter("filter_format")
        .ok_or(PageError::NotFound)?
        .to_owned();
    let values = admin_list::config_object(conn, &format!("filter.format.{id}"))
        .await?
        .ok_or(PageError::NotFound)?;
    let form = FilterStatusForm {
        enable,
        values,
        modules: ctx.modules.clone(),
        conn: Arc::clone(conn),
    };
    admin_list::form(&form, ctx, request).await
}

rupal_page::request_controller!(
    /// `entity_form.filter_format.enable` (`entity.filter_format.enable`).
    FilterFormatEnableController,
    "entity_form.filter_format.enable",
    |ctx, request| { status_page(ctx, request, true).await }
);

rupal_page::request_controller!(
    /// `entity_form.filter_format.disable` (`entity.filter_format.disable`).
    FilterFormatDisableController,
    "entity_form.filter_format.disable",
    |ctx, request| { status_page(ctx, request, false).await }
);

#[cfg(test)]
mod tests {
    use super::*;

    fn modules() -> Vec<String> {
        ["filter", "editor"].map(String::from).to_vec()
    }

    #[test]
    fn allowed_html_is_normalized_and_sorted() {
        assert_eq!(
            sort_allowed_html("<p>  <a href>\n<em>"),
            "<a href> <em> <p>"
        );
    }

    #[test]
    fn default_filters_are_left_out() {
        let format = arr(&[(
            "filters",
            Value::Array(arr(&[(
                "filter_autop",
                Value::Array(arr(&[
                    ("status", Value::Bool(true)),
                    ("weight", Value::Int(0)),
                ])),
            )])),
        )]);
        let list = instances(&format, &modules());
        // Enabled first.
        assert_eq!(list[0].definition.id, "filter_autop");
        assert!(list.iter().all(|i| i.definition.id != "filter_null"));
        let (filters, deps) = filters_to_save(&list);
        let keys: Vec<String> = filters.iter().map(|(k, _)| key_str(k)).collect();
        // filter_html and filter_url keep settings that differ from the
        // definition (form values are strings and integers, not booleans
        // until cast): here the merged settings equal the defaults.
        assert_eq!(keys, ["filter_autop"]);
        assert!(deps.is_empty());
    }

    #[test]
    fn a_configured_editor_filter_adds_the_editor_dependency() {
        let format = arr(&[(
            "filters",
            Value::Array(arr(&[(
                "editor_file_reference",
                Value::Array(arr(&[
                    ("status", Value::Bool(true)),
                    ("weight", Value::Int(11)),
                ])),
            )])),
        )]);
        let (_, deps) = filters_to_save(&instances(&format, &modules()));
        assert_eq!(deps, ["editor"]);
    }

    /// PHP's `filter.format.basic_html` dependencies after the same submit
    /// on the demo_umami scratch site: `full`, `medium_8_7`, `responsive_3x2`.
    #[test]
    fn media_embed_depends_on_its_view_modes() {
        let m = MediaEmbedOptions {
            view_modes: ["default", "full", "medium_8_7", "responsive_3x2"]
                .iter()
                .map(|v| ((*v).to_owned(), (*v).to_owned()))
                .collect(),
            media_types: Vec::new(),
        };
        let c = arr(&[(
            "settings",
            Value::Array(arr(&[
                ("default_view_mode", Value::str("medium_8_7")),
                (
                    "allowed_view_modes",
                    Value::Array(arr(&[
                        ("responsive_3x2", Value::str("responsive_3x2")),
                        ("full", Value::str("full")),
                        ("gone", Value::str("gone")),
                    ])),
                ),
            ])),
        )]);
        assert_eq!(
            media_embed_dependencies(&c, &m),
            [
                "core.entity_view_mode.media.full",
                "core.entity_view_mode.media.medium_8_7",
                "core.entity_view_mode.media.responsive_3x2",
            ]
        );
    }

    #[test]
    fn allowed_attributes_of_a_tag() {
        let html = "<a href hreflang> <drupal-media data-entity-type data-entity-uuid data-align='left center'> <p>";
        assert_eq!(
            allowed_attributes(html, "drupal-media"),
            Some(vec![
                "data-entity-type".to_owned(),
                "data-entity-uuid".to_owned(),
                "data-align".to_owned()
            ])
        );
        assert_eq!(allowed_attributes(html, "p"), Some(Vec::new()));
        assert_eq!(allowed_attributes(html, "drupal"), None);
    }
}
