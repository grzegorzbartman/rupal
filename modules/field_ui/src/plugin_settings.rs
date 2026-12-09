//! The widgets and formatters of the display forms: the plugin options of a field type
//! (`EntityDisplayFormBase::getApplicablePluginOptions()`), each plugin's
//! `settingsForm()` (the subform of the multistep "edit" button,
//! `EntityDisplayFormBase::buildFieldRow()`) and `settingsSummary()`, for
//! the field types of the Field UI of the standard profile. A plugin that
//! is not here answers 501 when its settings are edited.
//!
//! Golden test: `tests/plugins_golden.rs` against PHP's forms and summaries
//! (`parity/journeys/field-ui-bundles/plugins.php`).

use rupal_field::crud::DisplayContext;
use rupal_form::php::{self, t as tr};
use rupal_php_compat::{PhpArray, Value};
use rupal_render::markup::{markup_value, php_empty};

use crate::arr;

/// The site facts that the forms and summaries read.
#[derive(Debug, Clone, Default)]
pub struct SiteFacts {
    /// `ImageDerivativeUtilities::styleOptions(FALSE)`: `(id, label)`.
    pub image_styles: Vec<(String, String)>,
    /// `getViewModeOptions()` of the reference target types:
    /// `(target type, [(mode, label)])`, `default` first.
    pub view_modes: Vec<(String, Vec<(String, String)>)>,
    /// The date format config entities by ID: `(id, label, pattern)`.
    pub date_formats: Vec<(String, String, String)>,
    /// The request time (`TimeInterface::getRequestTime()`, also "now").
    pub request_time: i64,
    /// `date_default_timezone_get()`.
    pub timezone: String,
    /// `administer image styles` (the "Configure Image Styles" link).
    pub administer_image_styles: bool,
    /// The responsive image styles when the `responsive_image` module is
    /// installed (its formatter is then offered for image fields): `(id,
    /// label, hasImageStyleMappings())`.
    pub responsive_image_styles: Option<Vec<(String, String, bool)>>,
    /// `administer responsive image styles` (the "Configure Responsive
    /// Image Styles" link).
    pub administer_responsive_image_styles: bool,
}

impl SiteFacts {
    /// The view mode options of a target type (`default` when unknown).
    #[must_use]
    pub fn view_mode_options(&self, target_type: &str) -> Vec<(String, String)> {
        self.view_modes
            .iter()
            .find(|(t, _)| t == target_type)
            .map(|(_, m)| m.clone())
            .unwrap_or_else(|| vec![("default".into(), "Default".into())])
    }
}

/// What a settings form needs to know about the field.
#[derive(Debug, Clone, Copy)]
pub struct FieldInfo<'a> {
    /// The field name.
    pub name: &'a str,
    /// The field label.
    pub label: &'a str,
    /// The target entity type of the display.
    pub entity_type: &'a str,
    /// The field type.
    pub field_type: &'a str,
    /// The storage setting `target_type` of a reference field.
    pub target_type: &'a str,
    /// The storage setting `datetime_type` of a datetime field.
    pub datetime_type: &'a str,
    /// The field settings `on_label` / `off_label` of a boolean field.
    pub on_label: &'a str,
    /// See `on_label`.
    pub off_label: &'a str,
    /// The site facts.
    pub site: &'a SiteFacts,
}

const PLACEHOLDER_HELP: &str = "Text that will be shown inside the field until a value is entered. This hint is usually a sample value or a brief description of the expected format.";
const PHP_DATE_HELP: &str = "See <a href=\"https://www.php.net/manual/datetime.format.php#refsect1-datetime.format-parameters\" target=\"_blank\">the documentation for PHP date formats</a>.";

/// The plugins of a field in the UI (`getOptions()` of the widget or
/// formatter manager filtered by `isApplicable()`, in the managers'
/// definition order): `(plugin, label)`.
#[must_use]
pub fn plugin_options(
    context: DisplayContext,
    field: &str,
    field_type: &str,
    target_type: &str,
) -> Vec<(&'static str, &'static str)> {
    use DisplayContext::{Form, View};
    match (context, field_type, field) {
        (Form, _, "path") => vec![("path", "URL alias")],
        (Form, "string", _) => vec![("string_textfield", "Textfield")],
        (Form, "string_long", _) => vec![("string_textarea", "Text area (multiple rows)")],
        (Form, "text_long", _) => vec![("text_textarea", "Text area (multiple rows)")],
        (Form, "text_with_summary", _) => {
            vec![("text_textarea_with_summary", "Text area with a summary")]
        }
        (Form, "image", _) => vec![("image_image", "Image")],
        (Form, "file", _) => vec![("file_generic", "File")],
        (Form, "integer" | "decimal" | "float", _) => vec![("number", "Number field")],
        (Form, "boolean", _) => vec![
            ("options_buttons", "Check boxes/radio buttons"),
            ("boolean_checkbox", "Single on/off checkbox"),
        ],
        (Form, "created" | "timestamp", _) => {
            vec![("datetime_timestamp", "Datetime Timestamp")]
        }
        (Form, "datetime", _) => vec![
            ("datetime_default", "Date and time"),
            ("datetime_datelist", "Select list"),
        ],
        // DateRangeDefaultWidget / DateRangeDatelistWidget (datetime_range).
        (Form, "daterange", _) => vec![
            ("daterange_default", "Date and time range"),
            ("daterange_datelist", "Select list"),
        ],
        (Form, "email", _) => vec![("email_default", "Email")],
        (Form, "link", _) => vec![("link_default", "Link")],
        (Form, "list_string" | "list_integer" | "list_float", _) => vec![
            ("options_buttons", "Check boxes/radio buttons"),
            ("options_select", "Select list"),
        ],
        (Form, "entity_reference", _) => vec![
            ("options_buttons", "Check boxes/radio buttons"),
            ("entity_reference_autocomplete", "Autocomplete"),
            ("options_select", "Select list"),
            (
                "entity_reference_autocomplete_tags",
                "Autocomplete (Tags style)",
            ),
        ],
        (Form, "text", _) => vec![("text_textfield", "Text field")],
        (View, "string", _) => vec![("string", "Plain text")],
        (View, "string_long", _) => vec![("basic_string", "Plain text")],
        (View, "text_long" | "text", _) => {
            vec![("text_trimmed", "Trimmed"), ("text_default", "Default")]
        }
        (View, "text_with_summary", _) => vec![
            ("text_trimmed", "Trimmed"),
            ("text_summary_or_trimmed", "Summary or trimmed"),
            ("text_default", "Default"),
        ],
        (View, "image", _) => vec![("image", "Image"), ("image_url", "URL to image")],
        (View, "file", _) => vec![
            ("file_rss_enclosure", "RSS enclosure"),
            ("file_table", "Table of files"),
            ("file_url_plain", "URL to file"),
            ("file_default", "Generic file"),
        ],
        (View, "entity_reference", _) => {
            let mut out = Vec::new();
            // EntityReferenceTaxonomyTermRssFormatter / AuthorFormatter::
            // isApplicable(): the target type.
            match target_type {
                "taxonomy_term" => out.push(("entity_reference_rss_category", "RSS category")),
                "user" => out.push(("author", "Author")),
                _ => {}
            }
            out.extend([
                ("entity_reference_entity_view", "Rendered entity"),
                ("entity_reference_label", "Label"),
                ("entity_reference_entity_id", "Entity ID"),
            ]);
            out
        }
        (View, "integer", _) => vec![
            ("file_size", "Bytes (KB, MB, ...)"),
            ("number_unformatted", "Unformatted"),
            ("number_integer", "Default"),
        ],
        (View, "decimal" | "float", _) => vec![
            ("number_decimal", "Default"),
            ("number_unformatted", "Unformatted"),
        ],
        (View, "created" | "timestamp" | "changed", _) => {
            vec![("timestamp", "Default"), ("timestamp_ago", "Time ago")]
        }
        (View, "datetime", _) => vec![
            ("datetime_default", "Default"),
            ("datetime_time_ago", "Time ago"),
            ("datetime_plain", "Plain"),
            ("datetime_custom", "Custom"),
        ],
        (View, "daterange", _) => vec![
            ("daterange_default", "Default"),
            ("daterange_plain", "Plain"),
            ("daterange_custom", "Custom"),
        ],
        (View, "email", _) => vec![("email_mailto", "Email"), ("basic_string", "Plain text")],
        (View, "link", _) => vec![
            ("link", "Link"),
            ("link_separate", "Separate link text and URL"),
        ],
        (View, "list_string" | "list_integer" | "list_float", _) => {
            vec![("list_default", "Default"), ("list_key", "Key")]
        }
        (View, "boolean", _) => vec![("boolean", "Boolean")],
        // The comment module (installed by Rupal's `standard`).
        (Form, "comment", _) => vec![("comment_default", "Comment")],
        (View, "comment", _) => vec![("comment_default", "Comment list")],
        _ => Vec::new(),
    }
}

/// [`plugin_options`] with the plugins of the site's optional modules: the
/// `responsive_image` formatter of image fields when that module is
/// installed (`ResponsiveImageFormatter`, after the image module's
/// formatters in PHP's definition order).
#[must_use]
pub fn plugin_options_for_site(
    context: DisplayContext,
    field: &str,
    field_type: &str,
    target_type: &str,
    site: &SiteFacts,
) -> Vec<(&'static str, &'static str)> {
    let mut out = plugin_options(context, field, field_type, target_type);
    if matches!(context, DisplayContext::View)
        && field_type == "image"
        && site.responsive_image_styles.is_some()
    {
        out.push(("responsive_image", "Responsive image"));
    }
    out
}

/// `ResponsiveImageStyle::hasImageStyleMappings()` of the stored
/// `image_style_mappings`: one mapping that is not empty
/// (`isEmptyImageStyleMapping()`).
#[must_use]
pub fn has_image_style_mappings(mappings: &Value) -> bool {
    let Value::Array(list) = mappings else {
        return false;
    };
    list.iter().any(|(_, m)| {
        let Value::Array(m) = m else { return false };
        let mapping = setting(m, "image_mapping");
        match php::to_str(&setting(m, "image_mapping_type")).as_str() {
            "sizes" => match &mapping {
                Value::Array(a) => {
                    !php_empty(&setting(a, "sizes"))
                        && !php_empty(&setting(a, "sizes_image_styles"))
                }
                _ => false,
            },
            "image_style" => !php_empty(&mapping),
            _ => false,
        }
    })
}

/// The `#options` of the formatter's style select: the styles with
/// mappings, sorted by `ConfigEntityBase::sort()` (no weight: the labels
/// by `strnatcasecmp()`).
fn responsive_style_options(field: FieldInfo<'_>) -> PhpArray {
    let mut styles: Vec<&(String, String, bool)> = field
        .site
        .responsive_image_styles
        .iter()
        .flatten()
        .filter(|(_, _, mapped)| *mapped)
        .collect();
    styles.sort_by(|a, b| rupal_config::entity::strnatcasecmp(a.1.as_bytes(), b.1.as_bytes()));
    let mut out = PhpArray::new();
    for (id, label, _) in styles {
        out.insert(id.as_str(), Value::str(label));
    }
    out
}

/// The label of a widget or formatter (the `plugin-name` of the settings
/// subform): the label of its option in the plugin select.
#[must_use]
pub fn plugin_label<'a>(options: &[(&'a str, &'a str)], plugin: &str) -> &'a str {
    options
        .iter()
        .find(|(id, _)| *id == plugin)
        .map_or("", |(_, l)| *l)
}

/// `getLabel()` of the display's entity type (`@entity_label`).
#[must_use]
pub fn entity_label(entity_type: &str) -> &'static str {
    match entity_type {
        "node" => "Content",
        "user" => "User",
        "block_content" => "Content block",
        "taxonomy_term" => "Taxonomy term",
        "comment" => "Comment",
        "media" => "Media",
        _ => "Entity",
    }
}

/// `getSingularLabel()` of an entity type.
#[must_use]
pub fn singular_label(entity_type: &str) -> &'static str {
    match entity_type {
        "node" => "content item",
        "user" => "user",
        "block_content" => "content block",
        "taxonomy_term" => "taxonomy term",
        "comment" => "comment",
        "media" => "media item",
        _ => "entity",
    }
}

fn setting(settings: &PhpArray, key: &str) -> Value {
    settings.get(key).cloned().unwrap_or(Value::Null)
}

fn el(pairs: &[(&str, Value)]) -> Value {
    Value::Array(arr(pairs))
}

fn options(pairs: &[(&str, Value)]) -> Value {
    el(pairs)
}

fn textfield(title: &str, default: Value) -> Vec<(&'static str, Value)> {
    vec![
        ("#type", Value::str("textfield")),
        ("#title", tr(title, &[])),
        ("#default_value", default),
    ]
}

fn placeholder(settings: &PhpArray) -> Value {
    let mut e = textfield("Placeholder", setting(settings, "placeholder"));
    e.push(("#description", tr(PLACEHOLDER_HELP, &[])));
    el(&e)
}

fn checkbox(title: Value, default: Value) -> Value {
    el(&[
        ("#type", Value::str("checkbox")),
        ("#title", title),
        ("#default_value", default),
    ])
}

/// `#states` with one condition.
fn states(state: &str, selector: &str, condition: (&str, Value)) -> Value {
    el(&[(state, el(&[(selector, el(&[condition]))]))])
}

fn settings_name(field: &str, path: &str) -> String {
    format!("fields[{field}][settings_edit_form][settings]{path}")
}

fn image_style_options(field: FieldInfo<'_>) -> PhpArray {
    let mut styles = PhpArray::new();
    for (id, label) in &field.site.image_styles {
        styles.insert(id.as_str(), Value::str(label));
    }
    styles
}

/// The `image_style` select of `ImageFormatter` / `ImageUrlFormatter`.
fn image_style_select(settings: &PhpArray, field: FieldInfo<'_>) -> Value {
    el(&[
        ("#title", tr("Image style", &[])),
        ("#type", Value::str("select")),
        ("#default_value", setting(settings, "image_style")),
        ("#empty_option", tr("None (original image)", &[])),
        ("#options", Value::Array(image_style_options(field))),
        (
            "#description",
            el(&[
                ("#type", Value::str("link")),
                (
                    "#url",
                    rupal_theme::values::url_value(&rupal_routing::Url::from_route(
                        "entity.image_style.collection",
                        PhpArray::new(),
                        PhpArray::new(),
                    )),
                ),
                ("#title", tr("Configure Image Styles", &[])),
                ("#access", Value::Bool(field.site.administer_image_styles)),
            ]),
        ),
    ])
}

/// `DateFormatter::format($timestamp, $type)` with a pattern.
fn format_pattern(pattern: &str, timestamp: i64, timezone: &str) -> String {
    rupal_component::datetime::DateTimePlus::create_from_timestamp(
        timestamp,
        Some(timezone),
        &rupal_component::datetime::Settings::default(),
    )
    .ok()
    .and_then(|d| rupal_string_translation::format_date(&d, pattern, None))
    .unwrap_or_default()
}

/// `DateFormatter::format($timestamp, $type)` of a date format ID.
fn format_type(site: &SiteFacts, kind: &str, timestamp: i64, timezone: &str) -> String {
    let pattern = site
        .date_formats
        .iter()
        .find(|(id, _, _)| id == kind)
        .or_else(|| site.date_formats.iter().find(|(id, _, _)| id == "fallback"))
        .map(|(_, _, p)| p.as_str())
        .unwrap_or_default();
    format_pattern(pattern, timestamp, timezone)
}

/// `formatPlural($count, '@count minute', '@count minutes')`.
fn plural(count: i64, singular: &str, plural: &str) -> Value {
    #[allow(clippy::cast_precision_loss)]
    let text = rupal_string_translation::format_plural(count as f64, singular, plural, "", None);
    markup_value(&text.replace("@count", &count.to_string()))
}

/// `TimestampFormatter::getRefreshIntervals()`.
fn refresh_intervals() -> Vec<(i64, Value)> {
    vec![
        (0, tr("No refresh", &[])),
        (1, plural(1, "@count second", "@count seconds")),
        (15, plural(15, "@count second", "@count seconds")),
        (60, plural(1, "@count minute", "@count minutes")),
        (300, plural(5, "@count minute", "@count minutes")),
        (600, plural(10, "@count minute", "@count minutes")),
    ]
}

/// The time zone select options with a first option.
fn timezone_options(first: Value) -> Value {
    let mut out = PhpArray::new();
    out.insert("", first);
    for (k, v) in rupal_form::timezone::options_list_by_region(false).iter() {
        out.insert(k.clone(), v.clone());
    }
    Value::Array(out)
}

/// `BooleanFormatter::getOutputFormats()`: `(format, [on, off])`, `custom`
/// last.
fn boolean_formats(field: FieldInfo<'_>) -> Vec<(&'static str, [Value; 2])> {
    vec![
        (
            "default",
            [Value::str(field.on_label), Value::str(field.off_label)],
        ),
        ("yes-no", [tr("Yes", &[]), tr("No", &[])]),
        ("true-false", [tr("True", &[]), tr("False", &[])]),
        ("on-off", [tr("On", &[]), tr("Off", &[])]),
        (
            "enabled-disabled",
            [tr("Enabled", &[]), tr("Disabled", &[])],
        ),
        ("boolean", [Value::Int(1), Value::Int(0)]),
        ("unicode-yes-no", [Value::str("✔"), Value::str("✖")]),
    ]
}

/// `TimestampAgoFormatter::settingsForm()` (also `datetime_time_ago`).
fn time_ago_form(settings: &PhpArray, out: &mut PhpArray) {
    let help = || {
        tr(
            "Use <em>@interval</em> where you want the formatted interval text to appear.",
            &[],
        )
    };
    for (key, title) in [
        ("future_format", "Future format"),
        ("past_format", "Past format"),
    ] {
        out.insert(
            key,
            el(&[
                ("#type", Value::str("textfield")),
                ("#title", tr(title, &[])),
                ("#default_value", setting(settings, key)),
                ("#required", Value::Bool(true)),
                ("#description", help()),
            ]),
        );
    }
    let granularity = match setting(settings, "granularity") {
        v if php_empty(&v) => Value::Int(2),
        v => v,
    };
    out.insert(
        "granularity",
        el(&[
            ("#type", Value::str("number")),
            ("#title", tr("Granularity", &[])),
            (
                "#description",
                tr(
                    "How many time interval units should be shown in the formatted output.",
                    &[],
                ),
            ),
            ("#default_value", granularity),
            ("#min", Value::Int(1)),
            ("#max", Value::Int(7)),
        ]),
    );
}

/// `DateTimeRangeTrait::getFromToOptions()` (`DateTimeRangeDisplayOptions`).
const FROM_TO: &[(&str, &str)] = &[
    ("both", "Display both start and end dates"),
    ("start_date", "Display start date only"),
    ("end_date", "Display end date only"),
];

fn from_to_options() -> Value {
    let mut o = PhpArray::new();
    for (k, label) in FROM_TO {
        o.insert(*k, tr(label, &[]));
    }
    Value::Array(o)
}

/// `DateTimeFormatterBase::settingsForm()`: the time zone override.
fn timezone_override(settings: &PhpArray, out: &mut PhpArray) {
    out.insert(
        "timezone_override",
        el(&[
            ("#type", Value::str("select")),
            ("#title", tr("Time zone override", &[])),
            (
                "#description",
                tr("The time zone selected here will always be used", &[]),
            ),
            ("#options", timezone_options(tr("- None selected -", &[]))),
            ("#default_value", setting(settings, "timezone_override")),
        ]),
    );
}

/// `TimestampFormatter::settingsForm()`.
fn timestamp_form(settings: &PhpArray, field: FieldInfo<'_>, out: &mut PhpArray) {
    let site = field.site;
    let mut date_formats = PhpArray::new();
    for (id, label, pattern) in &site.date_formats {
        date_formats.insert(
            id.as_str(),
            tr(
                "@name format: @date",
                &[
                    ("@name", Value::str(label)),
                    (
                        "@date",
                        Value::str(&format_pattern(pattern, site.request_time, &site.timezone)),
                    ),
                ],
            ),
        );
    }
    date_formats.insert("custom", tr("Custom", &[]));
    let time_diff = php::arr(settings, "time_diff");
    let state = |path: &str, condition: (&str, Value)| {
        let mut list = PhpArray::new();
        list.push(el(&[(
            &format!(":input[name='{}']", settings_name(field.name, path)),
            el(&[condition]),
        )]));
        el(&[("visible", Value::Array(list))])
    };
    let enabled_state = || state("[time_diff][enabled]", ("checked", Value::Bool(true)));
    let interval_help = |example: &str| {
        tr(
            &format!(
                "Use the <code>@interval</code> placeholder to represent the formatted time difference interval. E.g. <code>@interval {example}</code> will be displayed as <em>2 hours 5 minutes {example}</em>."
            ),
            &[],
        )
    };
    let mut granularity = PhpArray::new();
    for n in 1..=7 {
        granularity.insert(n, Value::Int(n));
    }
    let mut refresh = PhpArray::new();
    for (k, v) in refresh_intervals() {
        refresh.insert(k, v);
    }
    out.insert(
        "time_diff",
        el(&[
            ("#tree", Value::Bool(true)),
            (
                "enabled",
                checkbox(
                    tr("Display as a time difference (e.g. '6 months ago')", &[]),
                    setting(&time_diff, "enabled"),
                ),
            ),
            (
                "future_format",
                el(&[
                    ("#type", Value::str("textfield")),
                    ("#title", tr("Future format", &[])),
                    ("#description", interval_help("hence")),
                    ("#default_value", setting(&time_diff, "future_format")),
                    ("#states", enabled_state()),
                ]),
            ),
            (
                "past_format",
                el(&[
                    ("#type", Value::str("textfield")),
                    ("#title", tr("Past format", &[])),
                    ("#description", interval_help("ago")),
                    ("#default_value", setting(&time_diff, "past_format")),
                    ("#states", enabled_state()),
                ]),
            ),
            (
                "granularity",
                el(&[
                    ("#type", Value::str("select")),
                    ("#title", tr("Time units", &[])),
                    (
                        "#description",
                        tr(
                            "How many time units will be used in formatting the time difference. For example, if '1' is selected then the displayed time difference will only contain a single time unit such as '2 years' or '5 minutes' never '2 years 3 months' or '5 minutes 8 seconds'.",
                            &[],
                        ),
                    ),
                    ("#default_value", setting(&time_diff, "granularity")),
                    ("#options", Value::Array(granularity)),
                    ("#states", enabled_state()),
                ]),
            ),
            (
                "refresh",
                el(&[
                    ("#type", Value::str("select")),
                    ("#title", tr("Refresh interval", &[])),
                    (
                        "#description",
                        tr(
                            "How often to refresh the displayed time difference. The time difference is refreshed on client-side, by JavaScript, without reloading the page.",
                            &[],
                        ),
                    ),
                    ("#default_value", setting(&time_diff, "refresh")),
                    ("#options", Value::Array(refresh)),
                    ("#states", enabled_state()),
                ]),
            ),
            (
                "description",
                el(&[
                    ("#type", Value::str("item")),
                    ("#title", tr("Fallback configuration", &[])),
                    (
                        "#description",
                        tr(
                            "The configuration below is used as a fallback when JavaScript is not available on the page.",
                            &[],
                        ),
                    ),
                    ("#states", enabled_state()),
                ]),
            ),
        ]),
    );
    out.insert(
        "date_format",
        el(&[
            ("#type", Value::str("select")),
            ("#title", tr("Date format", &[])),
            ("#options", Value::Array(date_formats.clone())),
            ("#default_value", setting(settings, "date_format")),
        ]),
    );
    out.insert(
        "custom_date_format",
        el(&[
            ("#type", Value::str("textfield")),
            ("#title", tr("Custom date format", &[])),
            ("#description", tr(PHP_DATE_HELP, &[])),
            ("#default_value", setting(settings, "custom_date_format")),
            (
                "#states",
                state("[date_format]", ("value", Value::str("custom"))),
            ),
        ]),
    );
    out.insert(
        "timezone",
        el(&[
            ("#type", Value::str("select")),
            ("#title", tr("Time zone", &[])),
            (
                "#options",
                timezone_options(tr("- Default site/user time zone -", &[])),
            ),
            ("#default_value", setting(settings, "timezone")),
        ]),
    );
    let tooltip = php::arr(settings, "tooltip");
    out.insert(
        "tooltip",
        el(&[
            ("#tree", Value::Bool(true)),
            (
                "date_format",
                el(&[
                    ("#type", Value::str("select")),
                    ("#title", tr("Tooltip date format", &[])),
                    (
                        "#description",
                        tr(
                            "Select the date format to be used for the title and displayed on mouse hover.",
                            &[],
                        ),
                    ),
                    ("#options", Value::Array(date_formats)),
                    ("#default_value", setting(&tooltip, "date_format")),
                    ("#empty_option", tr("- No tooltip -", &[])),
                ]),
            ),
            (
                "custom_date_format",
                el(&[
                    ("#type", Value::str("textfield")),
                    ("#title", tr("Tooltip custom date format", &[])),
                    (
                        "#description",
                        tr(
                            "See <a href=\"http://php.net/manual/function.date.php\" target=\"_blank\">the documentation for PHP date formats</a>.",
                            &[],
                        ),
                    ),
                    ("#default_value", setting(&tooltip, "custom_date_format")),
                    (
                        "#states",
                        state("[tooltip][date_format]", ("value", Value::str("custom"))),
                    ),
                ]),
            ),
        ]),
    );
}

/// The plugin's settings form with the current settings (`settings` has
/// the plugin's defaults merged in): `None` when it is not ported, an empty
/// array when the plugin has no settings form.
#[must_use]
#[allow(clippy::too_many_lines)]
pub fn settings_form(
    context: DisplayContext,
    plugin: &str,
    settings: &PhpArray,
    field: FieldInfo<'_>,
) -> Option<PhpArray> {
    use DisplayContext::{Form, View};
    let mut out = PhpArray::new();
    match (context, plugin) {
        (Form, "string_textfield" | "text_textfield") => {
            out.insert(
                "size",
                el(&[
                    ("#type", Value::str("number")),
                    ("#title", tr("Size of textfield", &[])),
                    ("#default_value", setting(settings, "size")),
                    ("#required", Value::Bool(true)),
                    ("#min", Value::Int(1)),
                ]),
            );
            out.insert("placeholder", placeholder(settings));
        }
        (Form, "string_textarea" | "text_textarea" | "text_textarea_with_summary") => {
            let rows_help = tr(
                "Default number of rows for the text area. A WYSIWYG editor may override this setting.",
                &[],
            );
            let mut rows = arr(&[
                ("#type", Value::str("number")),
                ("#title", tr("Rows", &[])),
                ("#default_value", setting(settings, "rows")),
                ("#required", Value::Bool(true)),
                ("#min", Value::Int(1)),
            ]);
            if plugin != "string_textarea" {
                rows.insert("#description", rows_help.clone());
            }
            out.insert("rows", Value::Array(rows));
            let mut p = match placeholder(settings) {
                Value::Array(a) => a,
                _ => PhpArray::new(),
            };
            p.insert("#type", Value::str("textarea"));
            out.insert("placeholder", Value::Array(p));
            // TextareaWithSummaryWidget of the contributed `text_with_summary`
            // module.
            if plugin == "text_textarea_with_summary" {
                out.insert(
                    "summary_rows",
                    el(&[
                        ("#type", Value::str("number")),
                        ("#title", tr("Summary rows", &[])),
                        ("#default_value", setting(settings, "summary_rows")),
                        ("#description", rows_help),
                        ("#required", Value::Bool(true)),
                        ("#min", Value::Int(1)),
                    ]),
                );
                out.insert(
                    "show_summary",
                    checkbox(
                        tr("Always show the summary field", &[]),
                        setting(settings, "show_summary"),
                    ),
                );
            }
        }
        (Form, "email_default") => {
            out.insert(
                "size",
                el(&[
                    ("#type", Value::str("number")),
                    ("#title", tr("Textfield size", &[])),
                    ("#default_value", setting(settings, "size")),
                    ("#required", Value::Bool(true)),
                    ("#min", Value::Int(1)),
                ]),
            );
            out.insert("placeholder", placeholder(settings));
        }
        (Form, "number") => {
            out.insert("placeholder", placeholder(settings));
        }
        (Form, "boolean_checkbox") => {
            out.insert(
                "display_label",
                el(&[
                    ("#type", Value::str("checkbox")),
                    (
                        "#title",
                        tr(
                            "Use field label instead of the \"On\" label as the label.",
                            &[],
                        ),
                    ),
                    ("#default_value", setting(settings, "display_label")),
                    ("#weight", Value::Int(-1)),
                ]),
            );
        }
        (Form, "link_default") => {
            let mut url = textfield("Placeholder for URL", setting(settings, "placeholder_url"));
            url.push(("#description", tr(PLACEHOLDER_HELP, &[])));
            out.insert("placeholder_url", el(&url));
            let mut title = textfield(
                "Placeholder for link text",
                setting(settings, "placeholder_title"),
            );
            title.push(("#description", tr(PLACEHOLDER_HELP, &[])));
            // LinkTitleVisibility::Disabled.
            title.push((
                "#states",
                states(
                    "invisible",
                    ":input[name=\"instance[settings][title]\"]",
                    ("value", Value::Int(0)),
                ),
            ));
            out.insert("placeholder_title", el(&title));
        }
        (Form, "datetime_datelist" | "daterange_datelist") => {
            // DateTimeDatelistWidget hides the time settings of date-only
            // fields, DateRangeDatelistWidget of all but date and time ones.
            let time_hidden = if plugin == "daterange_datelist" {
                field.datetime_type != "datetime"
            } else {
                field.datetime_type == "date"
            };
            out.insert(
                "date_order",
                el(&[
                    ("#type", Value::str("select")),
                    ("#title", tr("Date part order", &[])),
                    ("#default_value", setting(settings, "date_order")),
                    (
                        "#options",
                        options(&[
                            ("MDY", tr("Month/Day/Year", &[])),
                            ("DMY", tr("Day/Month/Year", &[])),
                            ("YMD", tr("Year/Month/Day", &[])),
                        ]),
                    ),
                ]),
            );
            if time_hidden {
                out.insert(
                    "time_type",
                    el(&[
                        ("#type", Value::str("hidden")),
                        ("#value", Value::str("none")),
                    ]),
                );
                out.insert(
                    "increment",
                    el(&[
                        ("#type", Value::str("hidden")),
                        ("#value", setting(settings, "increment")),
                    ]),
                );
            } else {
                out.insert(
                    "time_type",
                    el(&[
                        ("#type", Value::str("select")),
                        ("#title", tr("Time type", &[])),
                        ("#default_value", setting(settings, "time_type")),
                        (
                            "#options",
                            options(&[
                                ("24", tr("24 hour time", &[])),
                                ("12", tr("12 hour time", &[])),
                            ]),
                        ),
                    ]),
                );
                let mut increments = PhpArray::new();
                for n in [1, 5, 10, 15, 30] {
                    increments.insert(n, plural(n, "@count minute", "@count minutes"));
                }
                out.insert(
                    "increment",
                    el(&[
                        ("#type", Value::str("select")),
                        ("#title", tr("Time increments", &[])),
                        ("#default_value", setting(settings, "increment")),
                        ("#options", Value::Array(increments)),
                    ]),
                );
            }
        }
        (Form, "file_generic" | "image_image") => {
            // FileWidget::settingsForm(): the reference site has the
            // uploadprogress extension (notice hidden, radios enabled).
            out.insert(
                "notice",
                el(&[
                    ("#type", Value::str("container")),
                    (
                        "#markup",
                        tr(
                            "The UploadProgress PHP extension must be enabled to configure the progress indicator. Check the <a href=\":status\">status report</a> for more information.",
                            &[(":status", Value::str("/admin/reports/status"))],
                        ),
                    ),
                    ("#weight", Value::Int(16)),
                    ("#access", Value::Bool(false)),
                    ("#attributes", el(&[("role", Value::str("status"))])),
                ]),
            );
            out.insert(
                "progress_indicator",
                el(&[
                    ("#type", Value::str("radios")),
                    ("#title", tr("Progress indicator", &[])),
                    (
                        "#options",
                        options(&[
                            ("throbber", tr("Throbber", &[])),
                            ("bar", tr("Bar with progress meter", &[])),
                        ]),
                    ),
                    ("#default_value", setting(settings, "progress_indicator")),
                    (
                        "#description",
                        tr(
                            "The throbber display does not show the status of uploads but takes up less space. The progress bar is helpful for monitoring progress on large uploads.",
                            &[],
                        ),
                    ),
                    ("#weight", Value::Int(16)),
                    ("#disabled", Value::Bool(false)),
                ]),
            );
            if plugin == "image_image" {
                out.insert(
                    "preview_image_style",
                    el(&[
                        ("#title", tr("Preview image style", &[])),
                        ("#type", Value::str("select")),
                        ("#options", Value::Array(image_style_options(field))),
                        (
                            "#empty_option",
                            Value::str(&format!("<{}>", php::to_str(&tr("no preview", &[])))),
                        ),
                        ("#default_value", setting(settings, "preview_image_style")),
                        (
                            "#description",
                            tr(
                                "The preview image will be shown while editing the content.",
                                &[],
                            ),
                        ),
                        ("#weight", Value::Int(15)),
                    ]),
                );
            }
        }
        (Form, "entity_reference_autocomplete" | "entity_reference_autocomplete_tags") => {
            out.insert(
                "match_operator",
                el(&[
                    ("#type", Value::str("radios")),
                    ("#title", tr("Autocomplete matching", &[])),
                    ("#default_value", setting(settings, "match_operator")),
                    (
                        "#options",
                        options(&[
                            ("STARTS_WITH", tr("Starts with", &[])),
                            ("CONTAINS", tr("Contains", &[])),
                        ]),
                    ),
                    (
                        "#description",
                        tr(
                            "Select the method used to collect autocomplete suggestions. Note that <em>Contains</em> can cause performance issues on sites with thousands of entities.",
                            &[],
                        ),
                    ),
                ]),
            );
            out.insert(
                "match_limit",
                el(&[
                    ("#type", Value::str("number")),
                    ("#title", tr("Number of results", &[])),
                    ("#default_value", setting(settings, "match_limit")),
                    ("#min", Value::Int(0)),
                    (
                        "#description",
                        tr(
                            "The number of suggestions that will be listed. Use <em>0</em> to remove the limit.",
                            &[],
                        ),
                    ),
                ]),
            );
            out.insert(
                "size",
                el(&[
                    ("#type", Value::str("number")),
                    ("#title", tr("Size of textfield", &[])),
                    ("#default_value", setting(settings, "size")),
                    ("#min", Value::Int(1)),
                    ("#required", Value::Bool(true)),
                ]),
            );
            out.insert("placeholder", placeholder(settings));
        }
        (
            Form,
            "options_buttons" | "options_select" | "datetime_default" | "datetime_timestamp"
            | "daterange_default" | "path" | "comment_default",
        )
        | (
            View,
            "basic_string"
            | "text_default"
            | "number_unformatted"
            | "file_size"
            | "email_mailto"
            | "list_default"
            | "list_key"
            | "file_rss_enclosure"
            | "file_url_plain"
            | "entity_reference_entity_id"
            | "entity_reference_rss_category"
            | "author",
        ) => {}
        (View, "string") => {
            let label = entity_label(field.entity_type);
            let vars = [("@entity_label", Value::str(label))];
            out.insert(
                "link_to_entity",
                checkbox(
                    tr("Link to the @entity_label", &vars),
                    setting(settings, "link_to_entity"),
                ),
            );
            // Every entity type of the Field UI has an edit form.
            out.insert(
                "link_rel",
                el(&[
                    ("#type", Value::str("radios")),
                    ("#title", tr("Link destination", &[])),
                    (
                        "#options",
                        options(&[
                            ("canonical", tr("Link to view the @entity_label", &vars)),
                            ("edit-form", tr("Link to edit the @entity_label", &vars)),
                        ]),
                    ),
                    (
                        "#states",
                        states(
                            "visible",
                            &format!(
                                "input[name=\"{}\"]",
                                settings_name(field.name, "[link_to_entity]")
                            ),
                            ("checked", Value::Bool(true)),
                        ),
                    ),
                    ("#default_value", setting(settings, "link_rel")),
                    ("#access", Value::Bool(true)),
                ]),
            );
        }
        (View, "number_integer" | "number_decimal") => {
            out.insert(
                "thousand_separator",
                el(&[
                    ("#type", Value::str("select")),
                    ("#title", tr("Thousand marker", &[])),
                    (
                        "#options",
                        options(&[
                            ("", tr("- None -", &[])),
                            (".", tr("Decimal point", &[])),
                            (",", tr("Comma", &[])),
                            (" ", tr("Space", &[])),
                            ("\u{2009}", tr("Thin space", &[])),
                            ("'", tr("Apostrophe", &[])),
                        ]),
                    ),
                    ("#default_value", setting(settings, "thousand_separator")),
                    ("#weight", Value::Int(0)),
                ]),
            );
            out.insert(
                "prefix_suffix",
                el(&[
                    ("#type", Value::str("checkbox")),
                    ("#title", tr("Display prefix and suffix", &[])),
                    ("#default_value", setting(settings, "prefix_suffix")),
                    ("#weight", Value::Int(10)),
                ]),
            );
            if plugin == "number_decimal" {
                out.insert(
                    "decimal_separator",
                    el(&[
                        ("#type", Value::str("select")),
                        ("#title", tr("Decimal marker", &[])),
                        (
                            "#options",
                            options(&[(".", tr("Decimal point", &[])), (",", tr("Comma", &[]))]),
                        ),
                        ("#default_value", setting(settings, "decimal_separator")),
                        ("#weight", Value::Int(5)),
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
                        ("#weight", Value::Int(6)),
                    ]),
                );
            }
        }
        (View, "boolean") => {
            let mut formats = PhpArray::new();
            for (name, [on, off]) in boolean_formats(field) {
                let args = [("@on_label", on), ("@off_label", off)];
                formats.insert(
                    name,
                    if name == "default" {
                        tr("Field settings (@on_label / @off_label)", &args)
                    } else {
                        tr("@on_label / @off_label", &args)
                    },
                );
            }
            formats.insert("custom", tr("Custom", &[]));
            let custom = || {
                states(
                    "visible",
                    &format!("select[name=\"{}\"]", settings_name(field.name, "[format]")),
                    ("value", Value::str("custom")),
                )
            };
            out.insert(
                "format",
                el(&[
                    ("#type", Value::str("select")),
                    ("#title", tr("Output format", &[])),
                    ("#default_value", setting(settings, "format")),
                    ("#options", Value::Array(formats)),
                ]),
            );
            for (key, title) in [
                ("format_custom_true", "Custom output for TRUE"),
                ("format_custom_false", "Custom output for FALSE"),
            ] {
                let mut e = textfield(title, setting(settings, key));
                e.push(("#states", custom()));
                out.insert(key, el(&e));
            }
        }
        (View, "text_trimmed" | "text_summary_or_trimmed") => {
            out.insert(
                "trim_length",
                el(&[
                    ("#title", tr("Trimmed limit", &[])),
                    ("#type", Value::str("number")),
                    ("#field_suffix", tr("characters", &[])),
                    ("#default_value", setting(settings, "trim_length")),
                    (
                        "#description",
                        tr(
                            "If the summary is not set, the trimmed %label field will end at the last full sentence before this character limit.",
                            &[("%label", Value::str(field.label))],
                        ),
                    ),
                    ("#min", Value::Int(1)),
                    ("#required", Value::Bool(true)),
                ]),
            );
        }
        (View, "link" | "link_separate") => {
            let link = plugin == "link";
            let url_only = || {
                (
                    ":input[name*=\"url_only\"]",
                    el(&[("checked", Value::Bool(true))]),
                )
            };
            out.insert(
                "trim_length",
                el(&[
                    ("#type", Value::str("number")),
                    ("#title", tr("Trim link text length", &[])),
                    ("#field_suffix", tr("characters", &[])),
                    ("#default_value", setting(settings, "trim_length")),
                    ("#min", Value::Int(1)),
                    (
                        "#description",
                        tr("Leave blank to allow unlimited link text lengths.", &[]),
                    ),
                    ("#states", el(&[("invisible", el(&[url_only()]))])),
                ]),
            );
            out.insert(
                "url_only",
                el(&[
                    ("#type", Value::str("checkbox")),
                    ("#title", tr("URL only", &[])),
                    ("#default_value", setting(settings, "url_only")),
                    ("#access", Value::Bool(link)),
                ]),
            );
            out.insert(
                "url_plain",
                el(&[
                    ("#type", Value::str("checkbox")),
                    ("#title", tr("Show URL as plain text", &[])),
                    ("#default_value", setting(settings, "url_plain")),
                    ("#access", Value::Bool(link)),
                    ("#states", el(&[("visible", el(&[url_only()]))])),
                ]),
            );
            out.insert(
                "rel",
                el(&[
                    ("#type", Value::str("checkbox")),
                    ("#title", tr("Add rel=\"nofollow\" to links", &[])),
                    ("#return_value", Value::str("nofollow")),
                    ("#default_value", setting(settings, "rel")),
                ]),
            );
            out.insert(
                "target",
                el(&[
                    ("#type", Value::str("checkbox")),
                    ("#title", tr("Open link in new window", &[])),
                    ("#return_value", Value::str("_blank")),
                    ("#default_value", setting(settings, "target")),
                ]),
            );
        }
        (View, "timestamp") => timestamp_form(settings, field, &mut out),
        (View, "timestamp_ago" | "datetime_time_ago") => time_ago_form(settings, &mut out),
        (View, "datetime_default") => {
            timezone_override(settings, &mut out);
            let site = field.site;
            let mut formats = PhpArray::new();
            for (id, label, pattern) in &site.date_formats {
                formats.insert(
                    id.as_str(),
                    Value::str(&format!(
                        "{label} ({})",
                        format_pattern(pattern, site.request_time, &site.timezone)
                    )),
                );
            }
            out.insert(
                "format_type",
                el(&[
                    ("#type", Value::str("select")),
                    ("#title", tr("Date format", &[])),
                    (
                        "#description",
                        tr(
                            "Choose a format for displaying the date. Be sure to set a format appropriate for the field, i.e. omitting time for a field that only has a date.",
                            &[],
                        ),
                    ),
                    ("#options", Value::Array(formats)),
                    ("#default_value", setting(settings, "format_type")),
                ]),
            );
        }
        (View, "datetime_plain") => timezone_override(settings, &mut out),
        (View, "datetime_custom") => {
            timezone_override(settings, &mut out);
            out.insert(
                "date_format",
                el(&[
                    ("#type", Value::str("textfield")),
                    ("#title", tr("Date/time format", &[])),
                    ("#description", tr(PHP_DATE_HELP, &[])),
                    ("#default_value", setting(settings, "date_format")),
                ]),
            );
        }
        (View, "daterange_default" | "daterange_plain" | "daterange_custom") => {
            // The datetime formatter's form, then
            // DateTimeRangeTrait::dateTimeRangeSettingsForm().
            out = settings_form(
                context,
                &plugin.replacen("daterange", "datetime", 1),
                settings,
                field,
            )?;
            out.insert(
                "from_to",
                el(&[
                    ("#type", Value::str("select")),
                    ("#title", tr("Display", &[])),
                    ("#options", from_to_options()),
                    ("#default_value", setting(settings, "from_to")),
                ]),
            );
            out.insert(
                "separator",
                el(&[
                    ("#type", Value::str("textfield")),
                    ("#title", tr("Date separator", &[])),
                    (
                        "#description",
                        tr("The string to separate the start and end dates", &[]),
                    ),
                    ("#default_value", setting(settings, "separator")),
                    (
                        "#states",
                        states(
                            "visible",
                            &format!(
                                "select[name=\"{}\"]",
                                settings_name(field.name, "[from_to]")
                            ),
                            ("value", Value::str("both")),
                        ),
                    ),
                ]),
            );
        }
        (View, "file_default" | "file_table") => {
            out.insert(
                "use_description_as_link_text",
                el(&[
                    ("#title", tr("Use description as link text", &[])),
                    (
                        "#description",
                        tr(
                            "Replace the file name by its description when available",
                            &[],
                        ),
                    ),
                    ("#type", Value::str("checkbox")),
                    (
                        "#default_value",
                        setting(settings, "use_description_as_link_text"),
                    ),
                ]),
            );
        }
        (View, "image") => {
            out.insert("image_style", image_style_select(settings, field));
            out.insert(
                "image_link",
                el(&[
                    ("#title", tr("Link image to", &[])),
                    ("#type", Value::str("select")),
                    ("#default_value", setting(settings, "image_link")),
                    ("#empty_option", tr("Nothing", &[])),
                    (
                        "#options",
                        options(&[("content", tr("Content", &[])), ("file", tr("File", &[]))]),
                    ),
                ]),
            );
            let loading = php::arr(settings, "image_loading");
            out.insert(
                "image_loading",
                el(&[
                    ("#type", Value::str("details")),
                    ("#title", tr("Image loading", &[])),
                    ("#weight", Value::Int(10)),
                    (
                        "#description",
                        tr(
                            "Lazy render images with native image loading attribute (<em>loading=\"lazy\"</em>). This improves performance by allowing browsers to lazily load images.",
                            &[],
                        ),
                    ),
                    (
                        "attribute",
                        el(&[
                            ("#title", tr("Image loading attribute", &[])),
                            ("#type", Value::str("radios")),
                            ("#default_value", setting(&loading, "attribute")),
                            (
                                "#options",
                                options(&[
                                    ("lazy", tr("Lazy (<em>loading=\"lazy\"</em>)", &[])),
                                    ("eager", tr("Eager (<em>loading=\"eager\"</em>)", &[])),
                                ]),
                            ),
                            (
                                "#description",
                                tr(
                                    "Select the loading attribute for images. <a href=\":link\">Learn more about the loading attribute for images.</a>",
                                    &[(
                                        ":link",
                                        Value::str(
                                            "https://html.spec.whatwg.org/multipage/urls-and-fetching.html#lazy-loading-attributes",
                                        ),
                                    )],
                                ),
                            ),
                            (
                                "lazy",
                                el(&[(
                                    "#description",
                                    tr(
                                        "Delays loading the image until that section of the page is visible in the browser. When in doubt, lazy loading is recommended.",
                                        &[],
                                    ),
                                )]),
                            ),
                            (
                                "eager",
                                el(&[(
                                    "#description",
                                    tr(
                                        "Force browsers to download an image as soon as possible. This is the browser default for legacy reasons. Only use this option when the image is always expected to render.",
                                        &[],
                                    ),
                                )]),
                            ),
                        ]),
                    ),
                ]),
            );
        }
        (View, "image_url") => {
            out.insert("image_style", image_style_select(settings, field));
        }
        // ResponsiveImageFormatter.
        (View, "responsive_image") => {
            let style = setting(settings, "responsive_image_style");
            // LinkGenerator::generate() of `entity.responsive_image_style.
            // collection` (a site at the web root: no base path).
            let link = format!(
                "<a href=\"/admin/config/media/responsive-image-style\">{}</a>",
                rupal_component::html::escape(&php::to_str(&tr(
                    "Configure Responsive Image Styles",
                    &[]
                )))
            );
            out.insert(
                "responsive_image_style",
                el(&[
                    ("#title", tr("Responsive image style", &[])),
                    ("#type", Value::str("select")),
                    (
                        "#default_value",
                        if php_empty(&style) {
                            Value::Null
                        } else {
                            style
                        },
                    ),
                    ("#required", Value::Bool(true)),
                    ("#options", Value::Array(responsive_style_options(field))),
                    (
                        "#description",
                        el(&[
                            ("#markup", markup_value(&link)),
                            (
                                "#access",
                                Value::Bool(field.site.administer_responsive_image_styles),
                            ),
                        ]),
                    ),
                ]),
            );
            let loading = php::arr(settings, "image_loading");
            out.insert(
                "image_loading",
                el(&[
                    ("#type", Value::str("details")),
                    ("#title", tr("Image loading", &[])),
                    ("#weight", Value::Int(10)),
                    (
                        "#description",
                        tr(
                            "Lazy render images with native image loading attribute (<em>loading=\"lazy\"</em>). This improves performance by allowing browsers to lazily load images. See <a href=\"@url\">Lazy loading</a>.",
                            &[(
                                "@url",
                                Value::str(
                                    "https://developer.mozilla.org/en-US/docs/Web/Performance/Lazy_loading#images_and_iframes",
                                ),
                            )],
                        ),
                    ),
                    (
                        "attribute",
                        el(&[
                            ("#title", tr("Lazy loading attribute", &[])),
                            ("#type", Value::str("select")),
                            ("#default_value", setting(&loading, "attribute")),
                            (
                                "#options",
                                options(&[
                                    ("lazy", tr("Lazy", &[])),
                                    ("eager", tr("Eager", &[])),
                                ]),
                            ),
                            (
                                "#description",
                                tr(
                                    "Select the lazy loading attribute for images. <a href=\":link\">Learn more.</a>",
                                    &[(
                                        ":link",
                                        Value::str(
                                            "https://html.spec.whatwg.org/multipage/urls-and-fetching.html#lazy-loading-attributes",
                                        ),
                                    )],
                                ),
                            ),
                        ]),
                    ),
                ]),
            );
            out.insert(
                "image_link",
                el(&[
                    ("#title", tr("Link image to", &[])),
                    ("#type", Value::str("select")),
                    ("#default_value", setting(settings, "image_link")),
                    ("#empty_option", tr("Nothing", &[])),
                    (
                        "#options",
                        options(&[("content", tr("Content", &[])), ("file", tr("File", &[]))]),
                    ),
                ]),
            );
        }
        (View, "comment_default") => {
            // CommentDefaultFormatter: the view modes of the comment type
            // (`getViewModeOptionsByBundle()`: `default` only unless the
            // type has other enabled view displays).
            let modes = field.site.view_mode_options("comment");
            let mut options = PhpArray::new();
            for (id, label) in &modes {
                options.insert(id.as_str(), Value::str(label));
            }
            out.insert(
                "view_mode",
                el(&[
                    ("#type", Value::str("select")),
                    ("#title", tr("Comments view mode", &[])),
                    (
                        "#description",
                        tr(
                            "Select the view mode used to show the list of comments.",
                            &[],
                        ),
                    ),
                    ("#default_value", setting(settings, "view_mode")),
                    ("#options", Value::Array(options)),
                    ("#access", Value::Bool(modes.len() > 1)),
                ]),
            );
            let mut pagers = PhpArray::new();
            for n in 0..=10 {
                pagers.push(Value::Int(n));
            }
            out.insert(
                "pager_id",
                el(&[
                    ("#type", Value::str("select")),
                    ("#title", tr("Pager ID", &[])),
                    ("#options", Value::Array(pagers)),
                    ("#default_value", setting(settings, "pager_id")),
                    (
                        "#description",
                        tr(
                            "Unless you're experiencing problems with pagers related to this field, you should leave this at 0. If using multiple pagers on one page you may need to set this number to a higher value so as not to conflict within the ?page= array. Large values will add a lot of commas to your URLs, so avoid if possible.",
                            &[],
                        ),
                    ),
                ]),
            );
        }
        (View, "entity_reference_label") => {
            out.insert(
                "link",
                el(&[
                    ("#title", tr("Link label to the referenced entity", &[])),
                    ("#type", Value::str("checkbox")),
                    ("#default_value", setting(settings, "link")),
                ]),
            );
        }
        (View, "entity_reference_entity_view") => {
            let mut modes = PhpArray::new();
            for (id, label) in field.site.view_mode_options(field.target_type) {
                modes.insert(
                    id.as_str(),
                    if id == "default" {
                        tr("Default", &[])
                    } else {
                        Value::str(&label)
                    },
                );
            }
            out.insert(
                "view_mode",
                el(&[
                    ("#type", Value::str("select")),
                    ("#options", Value::Array(modes)),
                    ("#title", tr("View mode", &[])),
                    ("#default_value", setting(settings, "view_mode")),
                    ("#required", Value::Bool(true)),
                ]),
            );
        }
        _ => return None,
    }
    Some(out)
}

/// `t()` as a string.
fn text(template: &str, args: &[(&str, Value)]) -> String {
    php::to_str(&tr(template, args))
}

/// The placeholder line of a summary: `Placeholder: ...` or, with `none`,
/// `No placeholder`.
fn placeholder_line(settings: &PhpArray, none: bool) -> Option<String> {
    let p = setting(settings, "placeholder");
    if !php_empty(&p) {
        Some(text("Placeholder: @placeholder", &[("@placeholder", p)]))
    } else if none {
        Some(text("No placeholder", &[]))
    } else {
        None
    }
}

/// `$date->modify()` by a relative span: `sign` 1 or -1 of `1 year 1 month
/// 1 week 1 day 1 hour 1 minute` (and `1 second` with `seconds`).
fn relative(now: i64, timezone: &str, sign: i64, seconds: bool) -> i64 {
    let tz = jiff::tz::TimeZone::get(timezone).unwrap_or(jiff::tz::TimeZone::UTC);
    let Ok(ts) = jiff::Timestamp::from_second(now) else {
        return now;
    };
    let span = jiff::Span::new()
        .years(sign)
        .months(sign)
        .weeks(sign)
        .days(sign)
        .hours(sign)
        .minutes(sign)
        .seconds(if seconds { sign } else { 0 });
    ts.to_zoned_datetime(tz)
        .checked_add(span)
        .map_or(now, |z| z.timestamp().as_second())
}

/// `Future date: %display` / `Past date: %display` of the time ago
/// summaries.
fn time_ago_lines(
    site: &SiteFacts,
    future: &Value,
    past: &Value,
    granularity: i64,
    seconds: bool,
) -> Vec<String> {
    let now = site.request_time;
    let tz = site.timezone.as_str();
    let diff = |from: i64, to: i64| {
        rupal_token::date::format_diff_in(tz, from, to, granularity)
            .unwrap_or_else(|| text("0 seconds", &[]))
    };
    let until = diff(now, relative(now, tz, 1, seconds));
    let since = diff(relative(now, tz, -1, seconds), now);
    let display = |format: &Value, interval: &str| {
        markup_value(&php::format(
            &php::to_str(format),
            &[("@interval", Value::str(interval))],
        ))
    };
    vec![
        text(
            "Future date: %display",
            &[("%display", display(future, &until))],
        ),
        text(
            "Past date: %display",
            &[("%display", display(past, &since))],
        ),
    ]
}

/// The `Time zone: @timezone` line of the datetime formatters.
fn timezone_line(settings: &PhpArray, out: &mut Vec<String>) {
    let tz = setting(settings, "timezone_override");
    if !php_empty(&tz) {
        out.push(text("Time zone: @timezone", &[("@timezone", tz)]));
    }
}

fn image_style_line(settings: &PhpArray, key: &str, field: FieldInfo<'_>) -> Option<String> {
    let style = php::to_str(&setting(settings, key));
    field
        .site
        .image_styles
        .iter()
        .find(|(id, _)| *id == style)
        .map(|(_, label)| text("Image style: @style", &[("@style", Value::str(label))]))
}

/// `settingsSummary()` of a widget or formatter (`settings` with the
/// plugin's defaults merged in).
#[must_use]
#[allow(clippy::too_many_lines)]
pub fn settings_summary(
    context: DisplayContext,
    plugin: &str,
    settings: &PhpArray,
    field: FieldInfo<'_>,
) -> Vec<String> {
    use DisplayContext::{Form, View};
    let mut out = Vec::new();
    let on = |key: &str| !php_empty(&setting(settings, key));
    match (context, plugin) {
        (Form, "string_textfield" | "text_textfield") => {
            out.push(text(
                "Textfield size: @size",
                &[("@size", setting(settings, "size"))],
            ));
            out.extend(placeholder_line(settings, false));
        }
        (Form, "string_textarea" | "text_textarea" | "text_textarea_with_summary") => {
            out.push(text(
                "Number of rows: @rows",
                &[("@rows", setting(settings, "rows"))],
            ));
            out.extend(placeholder_line(settings, false));
            if plugin == "text_textarea_with_summary" {
                out.push(text(
                    "Number of summary rows: @rows",
                    &[("@rows", setting(settings, "summary_rows"))],
                ));
                if on("show_summary") {
                    out.push(text("Summary field will always be visible", &[]));
                }
            }
        }
        (Form, "email_default") => {
            out.extend(placeholder_line(settings, true));
            out.push(text(
                "Textfield size: @size",
                &[("@size", setting(settings, "size"))],
            ));
        }
        (Form, "number") => out.extend(placeholder_line(settings, true)),
        (Form, "boolean_checkbox") => out.push(text(
            "Use field label: @display_label",
            &[(
                "@display_label",
                tr(if on("display_label") { "Yes" } else { "No" }, &[]),
            )],
        )),
        (Form, "link_default") => {
            let title = setting(settings, "placeholder_title");
            let url = setting(settings, "placeholder_url");
            if php_empty(&title) && php_empty(&url) {
                out.push(text("No placeholders", &[]));
            } else {
                if !php_empty(&title) {
                    out.push(text(
                        "Title placeholder: @placeholder_title",
                        &[("@placeholder_title", title)],
                    ));
                }
                if !php_empty(&url) {
                    out.push(text(
                        "URL placeholder: @placeholder_url",
                        &[("@placeholder_url", url)],
                    ));
                }
            }
        }
        (Form, "datetime_datelist" | "daterange_datelist") => {
            out.push(text(
                "Date part order: @order",
                &[("@order", setting(settings, "date_order"))],
            ));
            let time_shown = if plugin == "daterange_datelist" {
                field.datetime_type == "datetime"
            } else {
                field.datetime_type != "date"
            };
            if time_shown {
                out.push(text(
                    "Time type: @time_type",
                    &[("@time_type", setting(settings, "time_type"))],
                ));
                out.push(text(
                    "Time increments: @increment",
                    &[("@increment", setting(settings, "increment"))],
                ));
            }
        }
        (Form, "file_generic" | "image_image") => {
            if plugin == "image_image" {
                let style = php::to_str(&setting(settings, "preview_image_style"));
                out.push(
                    field
                        .site
                        .image_styles
                        .iter()
                        .find(|(id, _)| *id == style)
                        .map_or_else(
                            || text("No preview", &[]),
                            |(_, label)| {
                                text(
                                    "Preview image style: @style",
                                    &[("@style", Value::str(label))],
                                )
                            },
                        ),
                );
            }
            out.push(text(
                "Progress indicator: @progress_indicator",
                &[(
                    "@progress_indicator",
                    setting(settings, "progress_indicator"),
                )],
            ));
        }
        (Form, "entity_reference_autocomplete" | "entity_reference_autocomplete_tags") => {
            let op = php::to_str(&setting(settings, "match_operator"));
            out.push(text(
                "Autocomplete matching: @match_operator",
                &[(
                    "@match_operator",
                    tr(
                        if op == "STARTS_WITH" {
                            "Starts with"
                        } else {
                            "Contains"
                        },
                        &[],
                    ),
                )],
            ));
            let limit = setting(settings, "match_limit");
            let size = if php_empty(&limit) {
                tr("unlimited", &[])
            } else {
                limit
            };
            out.push(text(
                "Autocomplete suggestion list size: @size",
                &[("@size", size)],
            ));
            out.push(text(
                "Textfield size: @size",
                &[("@size", setting(settings, "size"))],
            ));
            out.extend(placeholder_line(settings, true));
        }
        (View, "string") => {
            if on("link_to_entity") {
                let vars = [(
                    "@entity_type",
                    Value::str(singular_label(field.entity_type)),
                )];
                let rel = php::to_str(&setting(settings, "link_rel"));
                out.push(match rel.as_str() {
                    "canonical" => text("Link to view the @entity_type", &vars),
                    "edit-form" => text("Link to edit the @entity_type", &vars),
                    _ => text(
                        "Linked to @link_template",
                        &[("@link_template", Value::str(&rel))],
                    ),
                });
            }
        }
        (View, "number_integer" | "number_decimal") => {
            // NumericFormatterBase::settingsSummary(): 1234.1234567890.
            let sep = php::to_str(&setting(settings, "thousand_separator"));
            out.push(if plugin == "number_integer" {
                rupal_field::formatter::number_format(1_234.123_456_789, 0, "", &sep)
            } else {
                let scale = php::to_str(&setting(settings, "scale"))
                    .parse::<usize>()
                    .unwrap_or(2);
                rupal_field::formatter::number_format(
                    1_234.123_456_789,
                    scale,
                    &php::to_str(&setting(settings, "decimal_separator")),
                    &sep,
                )
            });
            if on("prefix_suffix") {
                out.push(text("Display with prefix and suffix.", &[]));
            }
        }
        (View, "boolean") => {
            let format = php::to_str(&setting(settings, "format"));
            if format == "custom" {
                out.push(text(
                    "Custom text: @true_label / @false_label",
                    &[
                        ("@true_label", setting(settings, "format_custom_true")),
                        ("@false_label", setting(settings, "format_custom_false")),
                    ],
                ));
            } else {
                let [t, f] = boolean_formats(field)
                    .into_iter()
                    .find(|(n, _)| *n == format)
                    .map_or([Value::Null, Value::Null], |(_, l)| l);
                out.push(text(
                    "Display: @true_label / @false_label",
                    &[("@true_label", t), ("@false_label", f)],
                ));
            }
        }
        (View, "text_trimmed" | "text_summary_or_trimmed") => out.push(text(
            "Trimmed limit: @trim_length characters",
            &[("@trim_length", setting(settings, "trim_length"))],
        )),
        (View, "link" | "link_separate") => {
            if on("trim_length") && !on("url_only") && !on("url_plain") {
                out.push(text(
                    "Link text trimmed to @limit characters",
                    &[("@limit", setting(settings, "trim_length"))],
                ));
            } else {
                out.push(text("Link text not trimmed", &[]));
            }
            if plugin == "link" && on("url_only") {
                out.push(text(
                    if on("url_plain") {
                        "Show URL only as plain-text"
                    } else {
                        "Show URL only"
                    },
                    &[],
                ));
            }
            if on("rel") {
                out.push(text(
                    "Add rel=\"@rel\"",
                    &[("@rel", setting(settings, "rel"))],
                ));
            }
            if on("target") {
                out.push(text("Open link in new window", &[]));
            }
        }
        (View, "timestamp") => {
            let time_diff = php::arr(settings, "time_diff");
            let mut date_format = php::to_str(&setting(settings, "date_format"));
            if date_format == "custom" {
                date_format = php::to_str(&setting(settings, "custom_date_format"));
            }
            if php::truthy(&time_diff, "enabled") {
                out.push(text("Displayed as a time difference", &[]));
                let granularity = php::to_str(&setting(&time_diff, "granularity"))
                    .parse::<i64>()
                    .unwrap_or(2);
                out.extend(time_ago_lines(
                    field.site,
                    &setting(&time_diff, "future_format"),
                    &setting(&time_diff, "past_format"),
                    granularity,
                    false,
                ));
                let refresh = php::to_str(&setting(&time_diff, "refresh"));
                if let Some((_, label)) = refresh_intervals()
                    .into_iter()
                    .find(|(k, _)| k.to_string() == refresh && *k != 0)
                {
                    out.push(text("Refresh every @interval", &[("@interval", label)]));
                }
                out.push(text(
                    "Disabled JavaScript format: @date_format",
                    &[("@date_format", Value::str(&date_format))],
                ));
            } else {
                out.push(text(
                    "Date format: @date_format",
                    &[("@date_format", Value::str(&date_format))],
                ));
            }
            let tooltip = php::arr(settings, "tooltip");
            let mut tip = php::to_str(&setting(&tooltip, "date_format"));
            if !rupal_render::markup::php_empty_str(&tip) {
                if tip == "custom" {
                    tip = php::to_str(&setting(&tooltip, "custom_date_format"));
                }
                out.push(text(
                    "Tooltip date format: @date_format",
                    &[("@date_format", Value::str(&tip))],
                ));
            }
            let tz = setting(settings, "timezone");
            if !php_empty(&tz) {
                out.push(text("Time zone: @timezone", &[("@timezone", tz)]));
            }
        }
        (View, "timestamp_ago" | "datetime_time_ago") => {
            let granularity = php::to_str(&setting(settings, "granularity"))
                .parse::<i64>()
                .unwrap_or(2);
            out.extend(time_ago_lines(
                field.site,
                &setting(settings, "future_format"),
                &setting(settings, "past_format"),
                granularity,
                true,
            ));
        }
        (View, "datetime_default") => {
            timezone_line(settings, &mut out);
            let site = field.site;
            let override_tz = php::to_str(&setting(settings, "timezone_override"));
            let tz = if override_tz.is_empty() {
                site.timezone.clone()
            } else {
                override_tz
            };
            let kind = php::to_str(&setting(settings, "format_type"));
            out.push(text(
                "Format: @display",
                &[(
                    "@display",
                    Value::str(&format_type(site, &kind, site.request_time, &tz)),
                )],
            ));
        }
        (View, "datetime_plain") => timezone_line(settings, &mut out),
        (View, "datetime_custom") => {
            timezone_line(settings, &mut out);
            // setTimeZone(): a date without time is in UTC.
            let tz = if field.datetime_type == "date" {
                "UTC"
            } else {
                field.site.timezone.as_str()
            };
            out.push(format_pattern(
                &php::to_str(&setting(settings, "date_format")),
                field.site.request_time,
                tz,
            ));
        }
        (View, "daterange_default" | "daterange_plain" | "daterange_custom") => {
            // The datetime formatter's lines, then
            // DateTimeRangeTrait::dateTimeRangeSettingsSummary().
            out = settings_summary(
                context,
                &plugin.replacen("daterange", "datetime", 1),
                settings,
                field,
            );
            let from_to = php::to_str(&setting(settings, "from_to"));
            if let Some((_, label)) = FROM_TO.iter().find(|(k, _)| *k == from_to) {
                out.push(text(label, &[]));
            }
            let separator = setting(settings, "separator");
            if !php_empty(&separator) && from_to == "both" {
                out.push(text("Separator: %separator", &[("%separator", separator)]));
            }
        }
        (View, "file_default" | "file_table") => {
            if on("use_description_as_link_text") {
                out.push(text("Use description as link text", &[]));
            }
        }
        (View, "image") => {
            out.push(
                image_style_line(settings, "image_style", field)
                    .unwrap_or_else(|| text("Original image", &[])),
            );
            match php::to_str(&setting(settings, "image_link")).as_str() {
                "content" => out.push(text("Linked to content", &[])),
                "file" => out.push(text("Linked to file", &[])),
                _ => {}
            }
            let loading = php::arr(settings, "image_loading");
            out.push(text(
                "Image loading: @attribute",
                &[("@attribute", setting(&loading, "attribute"))],
            ));
        }
        (View, "image_url") => out.push(
            image_style_line(settings, "image_style", field)
                .unwrap_or_else(|| text("Original image", &[])),
        ),
        (View, "responsive_image") => {
            // `$storage->load()`: any stored style, mappings or not.
            let style = php::to_str(&setting(settings, "responsive_image_style"));
            let label = field
                .site
                .responsive_image_styles
                .iter()
                .flatten()
                .find(|(id, _, _)| *id == style && !style.is_empty())
                .map(|(_, l, _)| l.clone());
            if let Some(label) = label {
                out.push(text(
                    "Responsive image style: @responsive_image_style",
                    &[("@responsive_image_style", Value::str(&label))],
                ));
                match php::to_str(&setting(settings, "image_link")).as_str() {
                    "content" => out.push(text("Linked to content", &[])),
                    "file" => out.push(text("Linked to file", &[])),
                    _ => {}
                }
            } else {
                out.push(text("Select a responsive image style.", &[]));
            }
            let loading = php::arr(settings, "image_loading");
            out.push(text(
                "Loading attribute: @attribute",
                &[("@attribute", setting(&loading, "attribute"))],
            ));
        }
        (View, "comment_default") => {
            let mode = php::to_str(&setting(settings, "view_mode"));
            let label = field
                .site
                .view_mode_options("comment")
                .into_iter()
                .find(|(id, _)| *id == mode)
                .map_or_else(|| "default".to_owned(), |(_, l)| l);
            out.push(text(
                "Comment view mode: @mode",
                &[("@mode", Value::str(&label))],
            ));
            let pager = setting(settings, "pager_id");
            if !php_empty(&pager) {
                out.push(text("Pager ID: @id", &[("@id", pager)]));
            }
        }
        (View, "entity_reference_label") => out.push(text(
            if on("link") {
                "Link to the referenced entity"
            } else {
                "No link"
            },
            &[],
        )),
        (View, "entity_reference_entity_view") => {
            let mode = php::to_str(&setting(settings, "view_mode"));
            let label = field
                .site
                .view_mode_options(field.target_type)
                .into_iter()
                .find(|(id, _)| *id == mode)
                .map_or_else(
                    || mode.clone(),
                    |(id, l)| {
                        if id == "default" {
                            text("Default", &[])
                        } else {
                            l
                        }
                    },
                );
            out.push(text("Rendered as @mode", &[("@mode", Value::str(&label))]));
        }
        _ => {}
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn site() -> SiteFacts {
        SiteFacts {
            timezone: "UTC".into(),
            ..SiteFacts::default()
        }
    }

    fn info(site: &SiteFacts) -> FieldInfo<'_> {
        FieldInfo {
            name: "field_x",
            label: "X",
            entity_type: "user",
            field_type: "string",
            target_type: "",
            datetime_type: "",
            on_label: "On",
            off_label: "Off",
            site,
        }
    }

    #[test]
    fn the_core_plugins_have_their_settings_forms() {
        let site = site();
        let settings = PhpArray::new();
        let keys = |c, p| {
            settings_form(c, p, &settings, info(&site)).map(|f| {
                f.iter()
                    .map(|(k, _)| String::from_utf8_lossy(&k.to_php_string()).into_owned())
                    .collect::<Vec<_>>()
            })
        };
        assert_eq!(
            keys(DisplayContext::Form, "string_textfield"),
            Some(vec!["size".to_owned(), "placeholder".to_owned()])
        );
        assert_eq!(
            keys(DisplayContext::View, "string"),
            Some(vec!["link_to_entity".to_owned(), "link_rel".to_owned()])
        );
        // No settings form: an empty form, no cog.
        assert_eq!(keys(DisplayContext::View, "list_default"), Some(Vec::new()));
        assert_eq!(
            keys(DisplayContext::Form, "text_textarea_with_summary"),
            Some(vec![
                "rows".to_owned(),
                "placeholder".to_owned(),
                "summary_rows".to_owned(),
                "show_summary".to_owned()
            ])
        );
        // Not ported: the multistep "edit" answers 501.
        assert_eq!(keys(DisplayContext::View, "media_thumbnail"), None);
        assert_eq!(
            keys(DisplayContext::View, "comment_default"),
            Some(vec!["view_mode".to_owned(), "pager_id".to_owned()])
        );
        assert_eq!(entity_label("taxonomy_term"), "Taxonomy term");
    }

    #[test]
    fn reference_formatters_follow_the_target_type() {
        let ids = |t| {
            plugin_options(DisplayContext::View, "field_r", "entity_reference", t)
                .into_iter()
                .map(|(id, _)| id)
                .collect::<Vec<_>>()
        };
        assert_eq!(ids("taxonomy_term")[0], "entity_reference_rss_category");
        assert_eq!(ids("user")[0], "author");
        assert_eq!(ids("node")[0], "entity_reference_entity_view");
    }
}
