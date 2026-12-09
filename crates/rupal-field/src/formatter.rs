//! The core formatters: default settings, `settingsSummary()` and
//! `viewElements()` as render arrays (PHP arrays, the input of
//! `rupal_render::Element::from_php()`).
//!
//! Objects of PHP render arrays are values here: a `Url` is
//! `['__url' => <uri string>, 'options' => [...]]` (the theme layer turns it
//! into a link later). What a formatter needs from the site (entity labels,
//! access, the host entity) comes from [`FormatterContext`].

use rupal_component::url_helper::AllowedProtocols;
use rupal_component::xss;
use rupal_php_compat::{PhpArray, Value};

use crate::definitions::array_union;

/// An error of a formatter.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FormatterError {
    /// The formatter is not ported.
    #[error("formatter `{0}` is not ported")]
    Unknown(String),
}

/// The referenced entity as a formatter sees it (`EntityReferenceFormatterBase`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReferencedEntity {
    /// `label()`
    pub label: String,
    /// `getCacheTags()`
    pub cache_tags: Vec<String>,
    /// View access, and the cache contexts of the access result.
    pub access: bool,
    /// The cache contexts of the entity view access result.
    pub access_contexts: Vec<String>,
    /// The cache contexts of the URL access result (labels with a link).
    pub link_contexts: Vec<String>,
    /// `toUrl()->toUriString()` (`route:entity.user.canonical;user=1`).
    pub uri: String,
    /// `language()->getId()` of the translation the formatter shows
    /// (`getEntitiesToView()`: the translation in the host item's language,
    /// else the default translation); the `hreflang` of label links.
    pub langcode: String,
}

/// The class of [`language_object`].
pub const LANGUAGE_CLASS: &str = "Drupal\\Core\\Language\\Language";

/// A `Language` object value with its ID (the `language` URL option of
/// `EntityBase::toUrl()`).
#[must_use]
pub fn language_object(langcode: &str) -> Value {
    let mut props = PhpArray::new();
    props.insert(
        rupal_php_compat::ArrayKey::Str(b"\0*\0id".to_vec()),
        Value::str(langcode),
    );
    Value::Object(rupal_php_compat::PhpObject {
        class: rupal_php_compat::ClassName::new(LANGUAGE_CLASS),
        props,
    })
}

/// A referenced file (`image` and `file_*` formatters).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ReferencedFile {
    /// `getFileUri()` (`public://s3/a.png`).
    pub uri: String,
    /// `getCacheTags()` (`file:1`).
    pub cache_tags: Vec<String>,
    /// `getFilename()`.
    pub filename: String,
    /// `getMimeType()`.
    pub filemime: String,
    /// `getSize()`.
    pub filesize: Option<i64>,
}

/// The lazy builder that renders one referenced entity with the view
/// builder of its entity type (`EntityReferenceEntityFormatter`:
/// `$view_builder->view($entity, $view_mode, $langcode)`; arguments: entity
/// type, ID, view mode, langcode). The module crate of the entity type
/// registers it (media); the host's view builder
/// stays synchronous. No cache keys: rendered in place.
pub const ENTITY_VIEW_LAZY_BUILDER: &str = "Drupal\\Core\\Entity\\EntityViewBuilder::view";

/// The `#cache` of an entity's view (`EntityViewBuilder::getBuildDefaults()`
/// of a cacheable view mode): keys, tags, contexts, bin. A lazy builder
/// element of [`ENTITY_VIEW_LAZY_BUILDER`] that PHP renders as the view
/// array itself (the media library widget, the views `rendered_entity`
/// field) carries it too: a GET then finds the item another render cached
/// (PHP: a form's `data-drupal-selector` is not in the cached markup) and
/// writes the item PHP writes; a POST renders it.
#[must_use]
pub fn entity_view_cache(
    entity_type: &str,
    id: i64,
    view_mode: &str,
    layout_builder: bool,
) -> PhpArray {
    let mut contexts = PhpArray::new();
    // hook_entity_build_defaults_alter() of layout_builder.
    if layout_builder {
        contexts.push(Value::str("route.name.is_layout_builder_ui"));
    }
    let list = |items: &[&str]| {
        let mut l = PhpArray::new();
        for i in items {
            l.push(Value::str(i));
        }
        Value::Array(l)
    };
    let mut cache = PhpArray::new();
    cache.insert(
        "tags",
        list(&[
            &format!("{entity_type}_view"),
            &format!("{entity_type}:{id}"),
        ]),
    );
    cache.insert("contexts", Value::Array(contexts));
    cache.insert("max-age", Value::Int(-1));
    cache.insert(
        "keys",
        list(&["entity_view", entity_type, &id.to_string(), view_mode]),
    );
    cache.insert("bin", Value::str("render"));
    cache
}

/// What `EditorFileReference::process()` reads of a file referenced by
/// UUID: the ID (cache tag), `createFileUrl()` and the image dimensions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditorFileFacts {
    /// `id()`.
    pub fid: i64,
    /// `createFileUrl()` (root-relative).
    pub url: String,
    /// Width and height of an image file.
    pub dimensions: Option<(u32, u32)>,
}

/// The `#rupal_editor_files` property of a `processed_text` element: the
/// files its text references (uuid => `[fid, url, width, height]` or
/// `FALSE`), read by the filter module's `editor_file_reference`. `None`
/// when the text references no file or the environment did not load one.
pub fn editor_files_value(env: &dyn FormatterEnvironment, text: &str) -> Option<Value> {
    if !text.to_lowercase().contains("data-entity-type=\"file\"") {
        return None;
    }
    let mut out = PhpArray::new();
    for uuid in rupal_entity::save::editor_file_uuids(text) {
        if out.contains_key(uuid.as_str()) {
            continue;
        }
        let v = match env.editor_file(&uuid)? {
            None => Value::Bool(false),
            Some(f) => {
                let mut a = PhpArray::new();
                a.insert("fid", Value::Int(f.fid));
                a.insert("url", Value::str(&f.url));
                if let Some((w, h)) = f.dimensions {
                    a.insert("width", Value::Int(i64::from(w)));
                    a.insert("height", Value::Int(i64::from(h)));
                }
                Value::Array(a)
            }
        };
        out.insert(uuid.as_str(), v);
    }
    Some(Value::Array(out))
}

/// A `processed_text` element with its `#rupal_editor_files`.
fn with_editor_files(mut element: PhpArray, env: &dyn FormatterEnvironment) -> PhpArray {
    let text = element
        .get("#text")
        .and_then(rupal_typed_data::php::to_string)
        .unwrap_or_default();
    if let Some(files) = editor_files_value(env, &text) {
        element.insert("#rupal_editor_files", files);
    }
    element
}

/// The class of the file objects that the `file_*` formatters put in
/// `#file` (a PHP object value: `uri`, `filename`, `filemime`, `filesize`).
pub const FILE_CLASS: &str = "Drupal\\file\\Entity\\File";

/// What formatters need from the site.
pub trait FormatterEnvironment: std::fmt::Debug {
    /// Loads a referenced entity (`EntityReferenceFormatterBase::prepareView()`).
    fn referenced_entity(&self, entity_type: &str, id: &str) -> Option<ReferencedEntity>;

    /// The referenced file of a file or image item (`file` entity).
    fn referenced_file(&self, _fid: &str) -> Option<ReferencedFile> {
        None
    }

    /// The file that formatted text references by `data-entity-uuid` (the
    /// `editor_file_reference` filter): `Some(None)` when no file has the
    /// UUID, `None` when the page did not load it (the filter then fails
    /// as not implemented).
    fn editor_file(&self, _uuid: &str) -> Option<Option<EditorFileFacts>> {
        None
    }

    /// The user account object (a PHP object value for `#account`) of a
    /// referenced user (`AuthorFormatter`).
    fn account(&self, _uid: &str) -> Option<Value> {
        None
    }

    /// `DateFormatter::format($timestamp, $type, $format, $timezone)`.
    fn format_date(&self, _timestamp: i64, _type: &str, _format: &str, _timezone: &str) -> String {
        String::new()
    }

    /// `ImageStyle::getCacheTags()` of an image style (empty when the
    /// style does not exist).
    fn image_style_cache_tags(&self, _style: &str) -> Vec<String> {
        Vec::new()
    }

    /// `getCacheTags()` of a responsive image style and of its image styles
    /// (`ResponsiveImageFormatter::viewElements()`); `None` when the style
    /// does not exist.
    fn responsive_image_style_cache_tags(&self, _id: &str) -> Option<Vec<String>> {
        None
    }

    /// The host entity's `toUrl()` as a URI string
    /// (`route:entity.user.canonical;user=1`) and its entity type, for
    /// formatters that link to the content (`image` with `image_link:
    /// content`); `None` when the host has no canonical URL here.
    fn host_entity_uri(&self) -> Option<(String, String)> {
        None
    }

    /// `FileUrlGenerator::generate($uri)` as a `base:` URI string, for the
    /// formatters that link to the file (`image_link: file`); `None` when
    /// the page cannot make it (the formatter answers 501).
    fn file_link_uri(&self, _uri: &str) -> Option<String> {
        None
    }

    /// `Url::fromUri($uri, $options)` of a link item: the `#url` value (a
    /// `Url` object value) and the URL's options; `None` when the page
    /// cannot resolve URIs (no path validator).
    fn link_url(&self, _uri: &str, _options: &PhpArray) -> Option<(Value, PhpArray)> {
        None
    }
}

/// An environment without entities.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoEntities;

impl FormatterEnvironment for NoEntities {
    fn referenced_entity(&self, _: &str, _: &str) -> Option<ReferencedEntity> {
        None
    }
}

/// The field and host entity of the items.
#[derive(Debug, Clone, Copy)]
pub struct FormatterContext<'a> {
    /// The field type.
    pub field_type: &'a str,
    /// `getFieldSettings()`: field settings + storage settings.
    pub field_settings: &'a PhpArray,
    /// The langcode of the items (`$item->getLangcode()`).
    pub item_langcode: &'a str,
    /// `$entity->isNew()` of the host entity.
    pub entity_is_new: bool,
    /// The site.
    pub env: &'a dyn FormatterEnvironment,
}

fn arr(pairs: &[(&str, Value)]) -> PhpArray {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    a
}

fn s(text: &str) -> Value {
    Value::str(text)
}

/// `ResponsiveImageStyle::getImageStyleIds()` of a
/// `responsive_image.styles.*` config object: the fallback style, then the
/// styles of the non-empty mappings, unique.
#[must_use]
pub fn responsive_image_style_ids(data: &PhpArray) -> Vec<String> {
    let mut ids = vec![text(data.get("fallback_image_style"))];
    if let Some(Value::Array(mappings)) = data.get("image_style_mappings") {
        for (_, m) in mappings.iter() {
            let Value::Array(m) = m else { continue };
            match (
                text(m.get("image_mapping_type")).as_str(),
                m.get("image_mapping"),
            ) {
                ("image_style", Some(v)) => ids.push(text(Some(v))),
                ("sizes", Some(Value::Array(im))) => {
                    let styles: Vec<String> = match im.get("sizes_image_styles") {
                        Some(Value::Array(s)) => s.iter().map(|(_, v)| text(Some(v))).collect(),
                        _ => Vec::new(),
                    };
                    if !text(im.get("sizes")).is_empty() && !styles.is_empty() {
                        ids.extend(styles);
                    }
                }
                _ => {}
            }
        }
    }
    let mut out: Vec<String> = Vec::new();
    for id in ids {
        if !id.is_empty() && !out.contains(&id) {
            out.push(id);
        }
    }
    out
}

/// The key of a formatter's item element that carries the field item's
/// `_attributes` (`NumericFormatterBase`'s `content`): the field preprocess
/// moves them to `items[delta].attributes`.
pub const ITEM_ATTRIBUTES: &str = "#rupal_item_attributes";

/// `defaultSettings()` of a formatter.
#[must_use]
pub fn default_settings(id: &str) -> Option<PhpArray> {
    Some(match id {
        "string" => arr(&[
            ("link_to_entity", Value::Bool(false)),
            ("link_rel", s("canonical")),
        ]),
        // LinkFormatter::defaultSettings().
        "link" => arr(&[
            ("trim_length", Value::Int(80)),
            ("url_only", Value::Bool(false)),
            ("url_plain", Value::Bool(false)),
            ("rel", s("")),
            ("target", s("")),
        ]),
        "number_integer" => arr(&[
            ("thousand_separator", s("")),
            ("prefix_suffix", Value::Bool(true)),
        ]),
        "number_decimal" => arr(&[
            ("thousand_separator", s("")),
            ("decimal_separator", s(".")),
            ("scale", Value::Int(2)),
            ("prefix_suffix", Value::Bool(true)),
        ]),
        "boolean" => arr(&[
            ("format", s("default")),
            ("format_custom_false", s("")),
            ("format_custom_true", s("")),
        ]),
        "entity_reference_label" => arr(&[("link", Value::Bool(true))]),
        "entity_reference_entity_view" => {
            arr(&[("view_mode", s("default")), ("link", Value::Bool(false))])
        }
        "file_default" => arr(&[("use_description_as_link_text", Value::Bool(true))]),
        "timestamp" => arr(&[
            ("date_format", s("medium")),
            ("custom_date_format", s("")),
            ("timezone", s("")),
            (
                "tooltip",
                Value::Array(arr(&[
                    ("date_format", s("long")),
                    ("custom_date_format", s("")),
                ])),
            ),
            (
                "time_diff",
                Value::Array(arr(&[
                    ("enabled", Value::Bool(false)),
                    ("future_format", s("@interval hence")),
                    ("past_format", s("@interval ago")),
                    ("granularity", Value::Int(2)),
                    ("refresh", Value::Int(60)),
                ])),
            ),
        ]),
        "responsive_image" => arr(&[
            ("responsive_image_style", s("")),
            ("image_link", s("")),
            (
                "image_loading",
                Value::Array(arr(&[("attribute", s("lazy"))])),
            ),
        ]),
        "image" => arr(&[
            ("image_style", s("")),
            ("image_link", s("")),
            (
                "image_loading",
                Value::Array(arr(&[("attribute", s("lazy"))])),
            ),
        ]),
        // DateTimeDefaultFormatter / DateTimePlainFormatter /
        // DateTimeCustomFormatter (+ DateTimeFormatterBase).
        "datetime_default" => arr(&[("format_type", s("medium")), ("timezone_override", s(""))]),
        "datetime_plain" => arr(&[("timezone_override", s(""))]),
        "datetime_custom" => arr(&[
            ("date_format", s("Y-m-d\\TH:i:s")),
            ("timezone_override", s("")),
        ]),
        // The datetime_range formatters: `dateTimeRangeDefaultSettings()` +
        // the datetime formatter's settings.
        "daterange_default" | "daterange_plain" | "daterange_custom" => {
            let mut out = arr(&[("from_to", s("both")), ("separator", s("-"))]);
            let parent = default_settings(&id.replacen("daterange", "datetime", 1))?;
            for (k, v) in parent.iter() {
                out.insert(k.clone(), v.clone());
            }
            out
        }
        // TextTrimmedFormatter: `trim_length` 600.
        "text_trimmed" | "text_summary_or_trimmed" => arr(&[("trim_length", Value::Int(600))]),
        "basic_string"
        | "number_unformatted"
        | "email_mailto"
        | "uri_link"
        | "list_key"
        | "list_default"
        | "text_default"
        | "entity_reference_entity_id"
        | "author" => PhpArray::new(),
        _ => return None,
    })
}

/// `ProcessedText::preRenderText()` (registered by the filter module).
pub const PRE_RENDER_TEXT: &str = "Drupal\\filter\\Element\\ProcessedText::preRenderText";
/// `TextTrimmedFormatter::preRenderSummary()` (registered by the filter
/// module, which owns `processed_text`).
pub const PRE_RENDER_SUMMARY: &str =
    "Drupal\\text\\Plugin\\Field\\FieldFormatter\\TextTrimmedFormatter::preRenderSummary";

/// `getSettings()`: stored settings + defaults.
///
/// # Errors
///
/// An unknown formatter.
pub fn settings(id: &str, stored: &PhpArray) -> Result<PhpArray, FormatterError> {
    let defaults = default_settings(id).ok_or_else(|| FormatterError::Unknown(id.to_owned()))?;
    Ok(array_union(stored, &defaults))
}

fn text(v: Option<&Value>) -> String {
    v.and_then(rupal_typed_data::php::to_string)
        .unwrap_or_default()
}

fn truthy(v: Option<&Value>) -> bool {
    v.is_some_and(rupal_typed_data::php::to_bool)
}

/// The label of `value` in the `allowed_values` setting of a list field:
/// the config form (a list of `value`/`label` maps,
/// `ListItemBase::storageSettingsFromConfigData()`) or the runtime form
/// (`value => label`).
fn allowed_value_label(field_settings: &PhpArray, value: &str) -> Option<String> {
    let Some(Value::Array(allowed)) = field_settings.get("allowed_values") else {
        return None;
    };
    allowed.iter().find_map(|(k, v)| match v {
        Value::Array(pair) if pair.contains_key("value") => {
            (text(pair.get("value")) == value).then(|| text(pair.get("label")))
        }
        label => (String::from_utf8_lossy(&k.to_php_string()) == value).then(|| text(Some(label))),
    })
}

/// PHP `number_format()` (round half away from zero; no `-0`).
#[must_use]
pub fn number_format(value: f64, decimals: usize, dec_point: &str, thousands: &str) -> String {
    let factor = 10f64.powi(i32::try_from(decimals).unwrap_or(0));
    let rounded = (value * factor).round() / factor;
    let negative = rounded < 0.0;
    let digits = format!("{:.*}", decimals, rounded.abs());
    let (int_part, frac) = digits.split_once('.').unwrap_or((&digits, ""));
    let mut grouped = String::new();
    for (n, c) in int_part.chars().enumerate() {
        if n > 0 && (int_part.len() - n) % 3 == 0 {
            grouped.push_str(thousands);
        }
        grouped.push(c);
    }
    let mut out = String::new();
    if negative {
        out.push('-');
    }
    out.push_str(&grouped);
    if decimals > 0 {
        out.push_str(dec_point);
        out.push_str(frac);
    }
    out
}

fn number_value(id: &str, value: &Value, settings: &PhpArray) -> String {
    let n = match value {
        Value::Int(n) => *n as f64,
        Value::Float(f) => *f,
        other => text(Some(other)).trim().parse().unwrap_or(0.0),
    };
    let thousands = text(settings.get("thousand_separator"));
    if id == "number_integer" {
        number_format(n, 0, "", &thousands)
    } else {
        let scale = settings
            .get("scale")
            .and_then(Value::as_int)
            .and_then(|s| usize::try_from(s).ok())
            .unwrap_or(2);
        number_format(
            n,
            scale,
            &text(settings.get("decimal_separator")),
            &thousands,
        )
    }
}

/// `FieldFilteredMarkup::create()`: XSS filter with the field allowed tags.
const FIELD_ALLOWED_TAGS: &[&str] = &[
    "a", "b", "big", "code", "del", "em", "i", "ins", "pre", "q", "small", "span", "strong", "sub",
    "sup", "tt", "ol", "ul", "li", "p", "br", "img",
];

pub(crate) fn field_filtered(text: &str) -> String {
    xss::filter(text, Some(FIELD_ALLOWED_TAGS), &AllowedProtocols::default())
}

fn plural(count: f64, singular: &str, plural: &str) -> String {
    if count == 1.0 {
        singular.to_owned()
    } else {
        plural.to_owned()
    }
}

/// `settingsSummary()`; `field_settings` are `getFieldSettings()`.
///
/// # Errors
///
/// An unknown formatter.
pub fn settings_summary(
    id: &str,
    stored: &PhpArray,
    field_settings: &PhpArray,
) -> Result<Vec<String>, FormatterError> {
    let st = settings(id, stored)?;
    Ok(match id {
        "string" if truthy(st.get("link_to_entity")) => {
            vec!["Link to view the content item".to_owned()]
        }
        "number_integer" | "number_decimal" => {
            let sample = if id == "number_integer" {
                Value::Int(1234)
            } else {
                Value::Float(1_234.123_456_789)
            };
            let mut out = vec![number_value(id, &sample, &st)];
            if truthy(st.get("prefix_suffix")) {
                out.push("Display with prefix and suffix.".to_owned());
            }
            out
        }
        "boolean" => {
            let format = text(st.get("format"));
            if format == "custom" {
                vec![format!(
                    "Custom text: {} / {}",
                    text(st.get("format_custom_true")),
                    text(st.get("format_custom_false"))
                )]
            } else {
                let (on, off) = boolean_labels(&format, field_settings);
                vec![format!("Display: {on} / {off}")]
            }
        }
        "entity_reference_label" => vec![if truthy(st.get("link")) {
            "Link to the referenced entity".to_owned()
        } else {
            "No link".to_owned()
        }],
        _ => Vec::new(),
    })
}

/// `BooleanFormatter::getOutputFormats()` for one format.
fn boolean_labels(format: &str, field_settings: &PhpArray) -> (String, String) {
    match format {
        "yes-no" => ("Yes".into(), "No".into()),
        "true-false" => ("True".into(), "False".into()),
        "on-off" => ("On".into(), "Off".into()),
        "enabled-disabled" => ("Enabled".into(), "Disabled".into()),
        "1-0" => ("1".into(), "0".into()),
        "unicode-yes-no" => ("\u{2714}".into(), "\u{2716}".into()),
        _ => {
            let on = field_settings
                .get("on_label")
                .map_or("On".into(), |v| text(Some(v)));
            let off = field_settings
                .get("off_label")
                .map_or("Off".into(), |v| text(Some(v)));
            (on, off)
        }
    }
}

fn external_url(uri: &str) -> Value {
    Value::Array(arr(&[
        ("__url", s(uri)),
        (
            "options",
            Value::Array(arr(&[("external", Value::Bool(true))])),
        ),
    ]))
}

/// `$url = $this->fileUrlGenerator->generate($file->getFileUri())` of the
/// image formatters (`image_link: file`): a `__url` value with the `base:`
/// URI.
fn file_link(
    ctx: &FormatterContext<'_>,
    uri: &str,
    formatter: &str,
) -> Result<Value, FormatterError> {
    let base = ctx.env.file_link_uri(uri).ok_or_else(|| {
        FormatterError::Unknown(format!("{formatter} (image_link file of {uri})"))
    })?;
    Ok(Value::Array(arr(&[("__url", s(&base))])))
}

fn list_of(items: &[String]) -> Value {
    let mut a = PhpArray::new();
    for i in items {
        a.push(s(i));
    }
    Value::Array(a)
}

/// The default image of an image field (`ImageFormatterBase::
/// getEntitiesToView()`, `ImageWidget::formElement()`): `getSetting(
/// 'default_image')` (the field's, `settings` being field + storage
/// settings), else the storage's when the field's `uuid` is empty; `None`
/// when neither has a `uuid`.
#[must_use]
pub fn default_image<'a>(
    settings: &'a PhpArray,
    storage_settings: &'a PhpArray,
) -> Option<&'a PhpArray> {
    let with_uuid = |s: &'a PhpArray| {
        s.get("default_image")
            .and_then(Value::as_array)
            .filter(|d| !text(d.get("uuid")).is_empty())
    };
    with_uuid(settings).or_else(|| with_uuid(storage_settings))
}

/// The UUID of a [`default_image`].
#[must_use]
pub fn default_image_uuid(default: &PhpArray) -> String {
    text(default.get("uuid"))
}

/// The runtime item of a default image (`ImageFormatterBase::
/// getEntitiesToView()`'s `setValue()`): the file's ID, `alt`, `title`,
/// `width`, `height` of the setting.
#[must_use]
pub fn default_image_item(default: &PhpArray, fid: i64) -> PhpArray {
    let get = |k: &str| default.get(k).cloned().unwrap_or(Value::Null);
    arr(&[
        ("target_id", s(&fid.to_string())),
        ("alt", get("alt")),
        ("title", get("title")),
        ("width", get("width")),
        ("height", get("height")),
    ])
}

/// The `#file` object of the `file_link` theme hook.
#[must_use]
pub fn file_object(file: &ReferencedFile) -> Value {
    let mut props = PhpArray::new();
    props.insert("uri", s(&file.uri));
    props.insert("filename", s(&file.filename));
    props.insert("filemime", s(&file.filemime));
    props.insert("filesize", file.filesize.map_or(Value::Null, Value::Int));
    Value::Object(rupal_php_compat::PhpObject {
        class: rupal_php_compat::ClassName::new(FILE_CLASS),
        props,
    })
}

/// `viewElements()` of a formatter: one render array per delta.
///
/// # Errors
///
/// An unknown formatter.
pub fn view_elements(
    id: &str,
    stored: &PhpArray,
    ctx: FormatterContext<'_>,
    items: &[PhpArray],
) -> Result<PhpArray, FormatterError> {
    let st = settings(id, stored)?;
    let mut out = PhpArray::new();
    for item in items {
        let value = item.get("value");
        let element = match id {
            // StringFormatter: `link_to_entity` links saved entities to
            // `toUrl()` (`#type link` around the value, `hreflang` from the
            // entity URL options).
            "string" | "basic_string" => {
                let view_value = arr(&[
                    ("#type", s("inline_template")),
                    ("#template", s("{{ value|nl2br }}")),
                    (
                        "#context",
                        Value::Array(arr(&[("value", value.cloned().unwrap_or(Value::Null))])),
                    ),
                ]);
                if id == "string" && truthy(st.get("link_to_entity")) && !ctx.entity_is_new {
                    let Some((uri, entity_type)) = ctx.env.host_entity_uri() else {
                        return Err(FormatterError::Unknown("string (link_to_entity)".into()));
                    };
                    // The rendered `{{ value|nl2br }}` (LinkGenerator renders
                    // a render array title).
                    let shown =
                        rupal_component::html::escape(&text(value)).replace('\n', "<br />\n");
                    arr(&[
                        ("#type", s("link")),
                        ("#title", rupal_render::markup::markup_value(&shown)),
                        (
                            "#url",
                            Value::Array(arr(&[
                                ("__url", s(&uri)),
                                (
                                    "options",
                                    Value::Array(arr(&[("entity_type", s(&entity_type))])),
                                ),
                            ])),
                        ),
                    ])
                } else {
                    view_value
                }
            }
            "number_integer" | "number_decimal" => {
                let raw = value.cloned().unwrap_or(Value::Null);
                let mut output = number_value(id, &raw, &st);
                if truthy(st.get("prefix_suffix")) {
                    let count = match &raw {
                        Value::Int(n) => *n as f64,
                        Value::Float(f) => *f,
                        other => text(Some(other)).parse().unwrap_or(0.0),
                    };
                    let part = |key: &str| {
                        ctx.field_settings.get(key).map_or_else(String::new, |v| {
                            let parts: Vec<String> =
                                text(Some(v)).split('|').map(field_filtered).collect();
                            match parts.as_slice() {
                                [one] => one.clone(),
                                [a, b, ..] => plural(count, a, b),
                                [] => String::new(),
                            }
                        })
                    };
                    output = format!("{}{output}{}", part("prefix"), part("suffix"));
                }
                // NumericFormatterBase: the raw value in a `content`
                // attribute of the item when the text differs from it
                // (`$item->_attributes`, set by EntityViewDisplay; PHP's
                // loose `!=` of the value and the output string).
                let raw_text = text(Some(&raw));
                if !raw_text.is_empty() && php_loose_ne(&raw_text, &output) {
                    arr(&[
                        ("#markup", s(&output)),
                        (
                            ITEM_ATTRIBUTES,
                            Value::Array(arr(&[("content", raw.clone())])),
                        ),
                    ])
                } else {
                    arr(&[("#markup", s(&output))])
                }
            }
            "number_unformatted" => arr(&[("#markup", value.cloned().unwrap_or(Value::Null))]),
            "boolean" => {
                let format = text(st.get("format"));
                let on = truthy(value);
                let markup = if format == "custom" {
                    text(st.get(if on {
                        "format_custom_true"
                    } else {
                        "format_custom_false"
                    }))
                } else {
                    let (t, f) = boolean_labels(&format, ctx.field_settings);
                    if on { t } else { f }
                };
                arr(&[("#markup", s(&markup))])
            }
            "email_mailto" => {
                let v = text(value);
                arr(&[
                    ("#type", s("link")),
                    ("#title", s(&v)),
                    ("#url", external_url(&format!("mailto:{v}"))),
                ])
            }
            "uri_link" => {
                let v = text(value);
                if v.is_empty() {
                    continue;
                }
                arr(&[
                    ("#type", s("link")),
                    ("#url", external_url(&v)),
                    ("#title", s(&v)),
                ])
            }
            "list_key" => arr(&[
                ("#markup", value.cloned().unwrap_or(Value::Null)),
                (
                    "#allowed_tags",
                    list_of(
                        &FIELD_ALLOWED_TAGS
                            .iter()
                            .map(|t| (*t).to_owned())
                            .collect::<Vec<_>>(),
                    ),
                ),
            ]),
            // OptionsDefaultFormatter: the label of the stored value in
            // `options_allowed_values()` (the storage's `allowed_values`,
            // translated by the config override of the page), else the value.
            "list_default" => {
                if ctx
                    .field_settings
                    .get("allowed_values_function")
                    .is_some_and(|f| !text(Some(f)).is_empty())
                {
                    return Err(FormatterError::Unknown(
                        "list_default (allowed_values_function)".into(),
                    ));
                }
                let raw = text(value);
                let label = allowed_value_label(ctx.field_settings, &raw);
                arr(&[
                    (
                        "#markup",
                        label.map_or_else(
                            || value.cloned().unwrap_or(Value::Null),
                            |l| Value::str(&l),
                        ),
                    ),
                    (
                        "#allowed_tags",
                        list_of(
                            &FIELD_ALLOWED_TAGS
                                .iter()
                                .map(|t| (*t).to_owned())
                                .collect::<Vec<_>>(),
                        ),
                    ),
                ])
            }
            "text_default" => with_editor_files(
                arr(&[
                    ("#type", s("processed_text")),
                    ("#text", value.cloned().unwrap_or(Value::Null)),
                    (
                        "#format",
                        item.get("format").cloned().unwrap_or(Value::Null),
                    ),
                    ("#langcode", s(ctx.item_langcode)),
                ]),
                ctx.env,
            ),
            // TextTrimmedFormatter / TextSummaryOrTrimmedFormatter: the
            // processed text, then `preRenderSummary()` (after the element
            // info's `preRenderText()`, `addTrimPreRender()`); a summary of
            // `text_summary_or_trimmed` is printed whole.
            "text_trimmed" | "text_summary_or_trimmed" => {
                let summary = item
                    .get("summary")
                    .filter(|v| rupal_typed_data::php::to_bool(v));
                let element = match summary {
                    Some(summary) if id == "text_summary_or_trimmed" => arr(&[
                        ("#type", s("processed_text")),
                        ("#text", summary.clone()),
                        (
                            "#format",
                            item.get("format").cloned().unwrap_or(Value::Null),
                        ),
                        ("#langcode", s(ctx.item_langcode)),
                    ]),
                    _ => arr(&[
                        ("#type", s("processed_text")),
                        ("#text", value.cloned().unwrap_or(Value::Null)),
                        (
                            "#format",
                            item.get("format").cloned().unwrap_or(Value::Null),
                        ),
                        ("#langcode", s(ctx.item_langcode)),
                        (
                            "#pre_render",
                            list_of(&[PRE_RENDER_TEXT.to_owned(), PRE_RENDER_SUMMARY.to_owned()]),
                        ),
                        (
                            "#text_summary_trim_length",
                            st.get("trim_length").cloned().unwrap_or(Value::Null),
                        ),
                    ]),
                };
                with_editor_files(element, ctx.env)
            }
            "entity_reference_entity_id" | "entity_reference_label" => {
                let target_type = text(ctx.field_settings.get("target_type"));
                let target_id = text(item.get("target_id"));
                let Some(entity) = ctx.env.referenced_entity(&target_type, &target_id) else {
                    continue;
                };
                if !entity.access {
                    continue;
                }
                let tags = list_of(&entity.cache_tags);
                if id == "entity_reference_entity_id" {
                    arr(&[
                        ("#plain_text", s(&target_id)),
                        ("#cache", Value::Array(arr(&[("tags", tags)]))),
                    ])
                } else if truthy(st.get("link")) {
                    // `toUrl()`: the `language` option is the entity's
                    // `LanguageInterface` object.
                    let options = arr(&[
                        ("entity_type", s(&target_type)),
                        ("language", language_object(&entity.langcode)),
                    ]);
                    arr(&[
                        ("#type", s("link")),
                        ("#title", s(&entity.label)),
                        (
                            "#url",
                            Value::Array(arr(&[
                                ("__url", s(&entity.uri)),
                                ("options", Value::Array(options.clone())),
                            ])),
                        ),
                        ("#options", Value::Array(options)),
                        (
                            "#cache",
                            Value::Array(arr(&[
                                ("contexts", list_of(&entity.link_contexts)),
                                ("tags", tags),
                                ("max-age", Value::Int(-1)),
                            ])),
                        ),
                    ])
                } else {
                    arr(&[
                        ("#plain_text", s(&entity.label)),
                        (
                            "#cache",
                            Value::Array(arr(&[
                                ("contexts", list_of(&entity.access_contexts)),
                                ("tags", tags),
                                ("max-age", Value::Int(-1)),
                            ])),
                        ),
                    ])
                }
            }
            "timestamp" => {
                let ts = value
                    .and_then(rupal_typed_data::php::to_string)
                    .and_then(|t| t.parse::<i64>().ok())
                    .unwrap_or(0);
                let tz = text(st.get("timezone"));
                let mut attributes = arr(&[(
                    "datetime",
                    s(&ctx.env.format_date(ts, "custom", "Y-m-d\\TH:i:sP", &tz)),
                )]);
                let tooltip = match st.get("tooltip") {
                    Some(Value::Array(t)) => t.clone(),
                    _ => PhpArray::new(),
                };
                let text_value = ctx.env.format_date(
                    ts,
                    &text(st.get("date_format")),
                    &text(st.get("custom_date_format")),
                    &tz,
                );
                if truthy(tooltip.get("date_format")) {
                    attributes.insert(
                        "title",
                        s(&ctx.env.format_date(
                            ts,
                            &text(tooltip.get("date_format")),
                            &text(tooltip.get("custom_date_format")),
                            &tz,
                        )),
                    );
                }
                let time_diff = match st.get("time_diff") {
                    Some(Value::Array(t)) => t.clone(),
                    _ => PhpArray::new(),
                };
                if truthy(time_diff.get("enabled")) {
                    return Err(FormatterError::Unknown("timestamp (time_diff)".into()));
                }
                arr(&[
                    ("#theme", s("time")),
                    ("#attributes", Value::Array(attributes)),
                    ("#text", s(&text_value)),
                    (
                        "#cache",
                        Value::Array(arr(&[("contexts", list_of(&["timezone".to_owned()]))])),
                    ),
                ])
            }
            "datetime_default" | "datetime_plain" | "datetime_custom" => {
                let kind = text(ctx.field_settings.get("datetime_type"));
                let Some(ts) = crate::widget::stored_date_timestamp(&text(value), &kind) else {
                    continue;
                };
                let date = DateFormatter {
                    id,
                    settings: &st,
                    kind: &kind,
                    env: ctx.env,
                };
                if id == "datetime_default" {
                    date.with_iso_attribute(ts)
                } else {
                    date.build(ts)
                }
            }
            "daterange_default" | "daterange_plain" | "daterange_custom" => {
                let kind = text(ctx.field_settings.get("datetime_type"));
                let (Some(start), Some(end)) = (
                    crate::widget::stored_date_timestamp(&text(value), &kind),
                    crate::widget::stored_date_timestamp(&text(item.get("end_value")), &kind),
                ) else {
                    continue;
                };
                let date = DateFormatter {
                    id,
                    settings: &st,
                    kind: &kind,
                    env: ctx.env,
                };
                let iso = id == "daterange_default";
                if start == end {
                    if iso {
                        date.with_iso_attribute(start)
                    } else {
                        date.build(start)
                    }
                } else {
                    // DateTimeRangeTrait::renderStartEnd(WithIsoAttribute)().
                    let from_to = text(st.get("from_to"));
                    let start_shown = matches!(from_to.as_str(), "both" | "start_date");
                    let end_shown = matches!(from_to.as_str(), "both" | "end_date");
                    let one = |ts: i64| {
                        Value::Array(if iso {
                            date.with_iso_attribute(ts)
                        } else {
                            date.build(ts)
                        })
                    };
                    let mut element = PhpArray::new();
                    if start_shown {
                        element.insert("start_date", one(start));
                    }
                    if start_shown && end_shown {
                        element.insert(
                            "separator",
                            Value::Array(arr(&[(
                                "#plain_text",
                                s(&format!(" {} ", text(st.get("separator")))),
                            )])),
                        );
                    }
                    if end_shown {
                        element.insert("end_date", one(end));
                    }
                    element
                }
            }
            "author" => {
                let target_id = text(item.get("target_id"));
                let Some(entity) = ctx.env.referenced_entity("user", &target_id) else {
                    continue;
                };
                if !entity.access {
                    continue;
                }
                let Some(account) = ctx.env.account(&target_id) else {
                    continue;
                };
                arr(&[
                    ("#theme", s("username")),
                    ("#account", account),
                    (
                        "#link_options",
                        Value::Array(arr(&[(
                            "attributes",
                            Value::Array(arr(&[("rel", s("author"))])),
                        )])),
                    ),
                    (
                        "#cache",
                        Value::Array(arr(&[("tags", list_of(&entity.cache_tags))])),
                    ),
                ])
            }
            // EntityReferenceEntityFormatter::viewElements(): the referenced
            // entity through its view builder (a lazy builder that the
            // entity type's module crate registers), with the cacheability
            // of the access result (`EntityReferenceFormatterBase::view()`).
            "entity_reference_entity_view" => {
                let target_type = text(ctx.field_settings.get("target_type"));
                let target_id = text(item.get("target_id"));
                let Some(entity) = ctx.env.referenced_entity(&target_type, &target_id) else {
                    continue;
                };
                if !entity.access {
                    continue;
                }
                let args = list_of(&[
                    target_type.clone(),
                    target_id.clone(),
                    text(st.get("view_mode")),
                    ctx.item_langcode.to_owned(),
                ]);
                let mut lazy = PhpArray::new();
                lazy.push(s(ENTITY_VIEW_LAZY_BUILDER));
                lazy.push(args);
                arr(&[
                    ("#lazy_builder", Value::Array(lazy)),
                    (
                        "#cache",
                        Value::Array(arr(&[
                            ("contexts", list_of(&entity.access_contexts)),
                            ("tags", list_of(&entity.cache_tags)),
                            ("max-age", Value::Int(-1)),
                        ])),
                    ),
                ])
            }
            // GenericFileFormatter::viewElements() (FileFormatterBase: only
            // displayed items, `FileItem::isDisplayed()`).
            "file_default" => {
                if truthy(ctx.field_settings.get("display_field")) && !truthy(item.get("display")) {
                    continue;
                }
                let fid = text(item.get("target_id"));
                let Some(file) = ctx.env.referenced_file(&fid) else {
                    continue;
                };
                let description = if truthy(st.get("use_description_as_link_text")) {
                    item.get("description").cloned().unwrap_or(Value::Null)
                } else {
                    Value::Null
                };
                arr(&[
                    ("#theme", s("file_link")),
                    ("#file", file_object(&file)),
                    ("#description", description),
                    (
                        "#cache",
                        Value::Array(arr(&[("tags", list_of(&file.cache_tags))])),
                    ),
                ])
            }
            "image" => {
                let fid = text(item.get("target_id"));
                let Some(file) = ctx.env.referenced_file(&fid) else {
                    continue;
                };
                let style = text(st.get("image_style"));
                let link = text(st.get("image_link"));
                // ImageFormatter::viewElements(): `content` links to the
                // host entity (`toUrl()`, with its language: `hreflang`).
                let url = match link.as_str() {
                    "" => Value::Null,
                    "content" if ctx.entity_is_new => Value::Null,
                    "content" => {
                        let Some((uri, entity_type)) = ctx.env.host_entity_uri() else {
                            return Err(FormatterError::Unknown(
                                "image (image_link content)".into(),
                            ));
                        };
                        Value::Array(arr(&[
                            ("__url", s(&uri)),
                            (
                                "options",
                                Value::Array(arr(&[("entity_type", s(&entity_type))])),
                            ),
                        ]))
                    }
                    "file" => file_link(&ctx, &file.uri, "image")?,
                    other => {
                        return Err(FormatterError::Unknown(format!(
                            "image (image_link {other})"
                        )));
                    }
                };
                let mut tags = if style.is_empty() {
                    Vec::new()
                } else {
                    ctx.env.image_style_cache_tags(&style)
                };
                for t in &file.cache_tags {
                    if !tags.contains(t) {
                        tags.push(t.clone());
                    }
                }
                let loading = match st.get("image_loading") {
                    Some(Value::Array(l)) => text(l.get("attribute")),
                    _ => "lazy".to_owned(),
                };
                let mut image_item = item.clone();
                image_item.insert("uri", s(&file.uri));
                arr(&[
                    ("#theme", s("image_formatter")),
                    ("#item", Value::Array(image_item)),
                    (
                        "#attributes",
                        Value::Array(arr(&[("loading", s(&loading))])),
                    ),
                    (
                        "#image_style",
                        if style.is_empty() {
                            Value::str("")
                        } else {
                            s(&style)
                        },
                    ),
                    ("#url", url),
                    ("#cache", Value::Array(arr(&[("tags", list_of(&tags))]))),
                ])
            }
            // ResponsiveImageFormatter::viewElements(): the cache tags of
            // the responsive style and its image styles (not the file's).
            "responsive_image" => {
                let fid = text(item.get("target_id"));
                let Some(file) = ctx.env.referenced_file(&fid) else {
                    continue;
                };
                // `content` links to the host entity, `file` to the file (the
                // file URL generator's `base:` URL), like the image formatter.
                let link = text(st.get("image_link"));
                let url = match link.as_str() {
                    "" => Value::Null,
                    "content" if ctx.entity_is_new => Value::Null,
                    "content" => {
                        let Some((uri, entity_type)) = ctx.env.host_entity_uri() else {
                            return Err(FormatterError::Unknown(
                                "responsive_image (image_link content)".into(),
                            ));
                        };
                        Value::Array(arr(&[
                            ("__url", s(&uri)),
                            (
                                "options",
                                Value::Array(arr(&[("entity_type", s(&entity_type))])),
                            ),
                        ]))
                    }
                    "file" => file_link(&ctx, &file.uri, "responsive_image")?,
                    other => {
                        return Err(FormatterError::Unknown(format!(
                            "responsive_image (image_link {other})"
                        )));
                    }
                };
                let id = text(st.get("responsive_image_style"));
                let (id, tags) = match ctx.env.responsive_image_style_cache_tags(&id) {
                    Some(tags) => (id, tags),
                    None => (String::new(), Vec::new()),
                };
                let loading = match st.get("image_loading") {
                    Some(Value::Array(l)) => text(l.get("attribute")),
                    _ => "lazy".to_owned(),
                };
                let mut image_item = item.clone();
                image_item.insert("uri", s(&file.uri));
                arr(&[
                    ("#theme", s("responsive_image_formatter")),
                    ("#item", Value::Array(image_item)),
                    (
                        "#attributes",
                        Value::Array(arr(&[("loading", s(&loading))])),
                    ),
                    ("#responsive_image_style_id", s(&id)),
                    ("#url", url),
                    ("#cache", Value::Array(arr(&[("tags", list_of(&tags))]))),
                ])
            }
            // LinkFormatter::viewElements() (`buildUrl()`: the item options,
            // `rel` and `target` attributes; the item title trimmed to
            // `trim_length`). The URL comes from the page's path validator
            // (`Url::fromUri()`).
            "link" => {
                let uri = text(item.get("uri"));
                let title = text(item.get("title"));
                if truthy(st.get("url_only")) || title.is_empty() {
                    return Err(FormatterError::Unknown("link (URL as text)".into()));
                }
                // Token replacement of the title (`[node:title]`) is not ported.
                if title.contains('[') {
                    return Err(FormatterError::Unknown("link (title tokens)".into()));
                }
                let mut options = match item.get("options") {
                    Some(Value::Array(o)) => o.clone(),
                    Some(Value::String(raw)) => match rupal_php_compat::unserialize(raw) {
                        Ok(Value::Array(o)) => o,
                        _ => PhpArray::new(),
                    },
                    _ => PhpArray::new(),
                };
                for key in ["rel", "target"] {
                    let v = text(st.get(key));
                    if !v.is_empty() {
                        let mut attrs = match options.get("attributes") {
                            Some(Value::Array(a)) => a.clone(),
                            _ => PhpArray::new(),
                        };
                        attrs.insert(key, s(&v));
                        options.insert("attributes", Value::Array(attrs));
                    }
                }
                let Some((url, url_options)) = ctx.env.link_url(&uri, &options) else {
                    return Err(FormatterError::Unknown(format!("link ({uri})")));
                };
                let trim = st.get("trim_length").map_or(0, |v| match v {
                    Value::Int(i) => *i,
                    other => text(Some(other)).parse().unwrap_or(0),
                });
                let link_title = if trim > 0 {
                    rupal_component::unicode::truncate(&title, trim, false, true, 1)
                } else {
                    title
                };
                arr(&[
                    ("#type", s("link")),
                    ("#title", s(&link_title)),
                    ("#options", Value::Array(url_options)),
                    ("#url", url),
                ])
            }
            other => return Err(FormatterError::Unknown(other.to_owned())),
        };
        out.push(Value::Array(element));
    }
    let _ = ctx.entity_is_new;
    Ok(out)
}

/// `DateTimeFormatterBase` of the datetime and daterange formatters: one
/// date (a timestamp) of a field with the storage setting `datetime_type`.
struct DateFormatter<'a> {
    id: &'a str,
    settings: &'a PhpArray,
    kind: &'a str,
    env: &'a dyn FormatterEnvironment,
}

impl DateFormatter<'_> {
    /// `formatDate()` after `setTimeZone()`: the time zone override, else
    /// UTC for date-only fields and the user's time zone (the site default
    /// here, `""`) for the others.
    fn format(&self, ts: i64) -> String {
        let override_tz = text(self.settings.get("timezone_override"));
        let tz = if !override_tz.is_empty() {
            override_tz
        } else if self.kind == "date" {
            "UTC".into()
        } else {
            String::new()
        };
        if self.id.ends_with("_default") {
            self.env
                .format_date(ts, &text(self.settings.get("format_type")), "", &tz)
        } else if self.id.ends_with("_plain") {
            let format = if self.kind == "date" {
                "Y-m-d"
            } else {
                "Y-m-d\\TH:i:s"
            };
            self.env.format_date(ts, "custom", format, &tz)
        } else {
            self.env
                .format_date(ts, "custom", &text(self.settings.get("date_format")), &tz)
        }
    }

    fn timezone_cache() -> Value {
        Value::Array(arr(&[("contexts", list_of(&["timezone".to_owned()]))]))
    }

    /// `buildDate()`.
    fn build(&self, ts: i64) -> PhpArray {
        arr(&[
            ("#markup", s(&self.format(ts))),
            ("#cache", Self::timezone_cache()),
        ])
    }

    /// `buildDateWithIsoAttribute()`.
    fn with_iso_attribute(&self, ts: i64) -> PhpArray {
        let iso = format!(
            "{}Z",
            crate::widget::format_in(ts, "UTC", "Y-m-d\\TH:i:s").unwrap_or_default()
        );
        arr(&[
            ("#theme", s("time")),
            ("#text", s(&self.format(ts))),
            ("#attributes", Value::Array(arr(&[("datetime", s(&iso))]))),
            ("#cache", Self::timezone_cache()),
        ])
    }
}

/// PHP 8's `$value != $output` of a field value and a formatted string:
/// two numeric strings compare as numbers (`"1234.5" == "1234.50"`),
/// anything else as strings.
fn php_loose_ne(value: &str, output: &str) -> bool {
    let numeric = |s: &str| {
        let t = s.trim_matches([' ', '\t', '\n', '\r', '\x0b', '\x0c']);
        let body = t.strip_prefix(['+', '-']).unwrap_or(t);
        if body.is_empty()
            || !body.starts_with(|c: char| c.is_ascii_digit() || c == '.')
            || !body
                .chars()
                .all(|c| c.is_ascii_digit() || matches!(c, '.' | 'e' | 'E' | '+' | '-'))
        {
            return None;
        }
        t.parse::<f64>().ok()
    };
    match (numeric(value), numeric(output)) {
        (Some(a), Some(b)) => a != b,
        _ => value != output,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numeric_content_attribute_uses_php_loose_comparison() {
        assert!(!php_loose_ne("1234.5", "1234.50"));
        assert!(!php_loose_ne("5", "5"));
        assert!(php_loose_ne("2.5", "3"));
        assert!(php_loose_ne("98765", "98 765"));
        assert!(php_loose_ne("1", "$1 item"));
        assert!(php_loose_ne("1234567.891", "1.234.567,891 kg"));
    }

    #[test]
    fn number_format_like_php() {
        assert_eq!(number_format(1_234_567.0, 0, "", ","), "1,234,567");
        assert_eq!(number_format(2.5, 0, ".", ""), "3");
        assert_eq!(number_format(-0.4, 0, ".", ""), "0");
        assert_eq!(number_format(1234.5, 2, ".", ""), "1234.50");
    }

    #[test]
    fn allowed_value_labels_of_list_fields() {
        // The config form (umami's field_difficulty) and the runtime form.
        let mut pair = PhpArray::new();
        pair.insert("value", s("easy"));
        pair.insert("label", s("Easy"));
        let mut list = PhpArray::new();
        list.push(Value::Array(pair));
        let mut settings = PhpArray::new();
        settings.insert("allowed_values", Value::Array(list));
        assert_eq!(
            allowed_value_label(&settings, "easy").as_deref(),
            Some("Easy")
        );
        assert_eq!(allowed_value_label(&settings, "hard"), None);
        let mut map = PhpArray::new();
        map.insert(1, s("One"));
        settings.insert("allowed_values", Value::Array(map));
        assert_eq!(allowed_value_label(&settings, "1").as_deref(), Some("One"));
    }
}
