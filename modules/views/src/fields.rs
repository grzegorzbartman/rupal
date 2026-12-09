//! The values of the simple field plugins: `render()` of `Boolean`, `Date`, `NumericField`, `Url`, `Markup`,
//! `Custom` and the entity links, and the empty handling of
//! `FieldPluginBase::advancedRender()`/`renderText()`. The functions return
//! HTML-safe text (what PHP's `ViewsRenderPipelineMarkup` carries); the
//! row renderers (`render.rs`) wrap it in render arrays. The values are
//! compared with PHP's (`tests/plugins_golden.rs`, the `render-*` cases).

use rupal_component::html::escape;
use rupal_component::xss::filter_admin;
use rupal_form::php;
use rupal_php_compat::{PhpArray, Value};

use crate::handlers::{Field, FieldPlugin};

/// `Xss::filterAdmin()` with the default protocols.
fn xss_admin(s: &str) -> String {
    filter_admin(s, &rupal_routing::default_filter_protocols())
}

fn opt(options: &PhpArray, key: &str) -> String {
    php::to_str(options.get(key).unwrap_or(&Value::Null))
}

fn translate(s: &str) -> String {
    rupal_string_translation::translate(s, "").into_owned()
}

/// `Boolean::render()`: the value (after `not`) in the output format
/// (`yes-no` default and fallback; `custom` through `Xss::filterAdmin()`).
#[must_use]
pub fn boolean(options: &PhpArray, value: Option<&str>) -> String {
    let mut on = value.is_some_and(|v| !rupal_render::markup::php_empty_str(v));
    if php::truthy(options, "not") {
        on = !on;
    }
    let (yes, no) = match opt(options, "type").as_str() {
        "custom" => {
            let key = if on {
                "type_custom_true"
            } else {
                "type_custom_false"
            };
            return xss_admin(&opt(options, key));
        }
        "true-false" => ("True", "False"),
        "on-off" => ("On", "Off"),
        "enabled-disabled" => ("Enabled", "Disabled"),
        "boolean" => return if on { "1" } else { "0" }.to_owned(),
        "unicode-yes-no" => return if on { "✔" } else { "✖" }.to_owned(),
        _ => ("Yes", "No"),
    };
    escape(&translate(if on { yes } else { no }))
}

/// The site facts of a date output.
pub struct DateFacts<'a> {
    /// The request time (`REQUEST_TIME`).
    pub now: i64,
    /// The site's default time zone.
    pub timezone: &'a str,
    /// `DateFormatter::format($timestamp, $type, $format, $timezone)`.
    pub format: &'a dyn Fn(i64, &str, &str, &str) -> String,
}

impl std::fmt::Debug for DateFacts<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DateFacts")
            .field("now", &self.now)
            .field("timezone", &self.timezone)
            .finish_non_exhaustive()
    }
}

/// `DateFormatter::formatDiff($from, $to)`: strict (`0 seconds` when
/// `from > to`) or not (the absolute difference).
fn format_diff(tz: &str, from: i64, to: i64, granularity: i64, strict: bool) -> String {
    let (a, b) = if !strict && from > to {
        (to, from)
    } else {
        (from, to)
    };
    rupal_token::date::format_diff_in(tz, a, b, granularity)
        .map_or_else(|| translate("0 seconds"), |s| escape(&s))
}

/// `t('%time ago')` and `t('%time hence')`.
fn placeholder_text(template: &str, time: &str) -> String {
    php::to_str(&php::t(
        template,
        &[(
            "%time",
            rupal_render::markup::markup_value(&rupal_component::html::decode_entities(time)),
        )],
    ))
}

/// `Date::render()`: the timestamp in the `date_format` (a date format ID,
/// `custom`, or the time ago/hence/span formats with the granularity in
/// `custom_date_format`); `None` for an empty value.
#[must_use]
pub fn date(options: &PhpArray, value: Option<&str>, facts: &DateFacts<'_>) -> Option<String> {
    let value = value.filter(|v| !rupal_render::markup::php_empty_str(v))?;
    let timestamp = rupal_typed_data::php::to_int(&Value::str(value));
    let format = match opt(options, "date_format") {
        f if f.is_empty() => "small".to_owned(),
        f => f,
    };
    let custom = opt(options, "custom_date_format");
    let granularity = custom.trim().parse::<f64>().ok().map_or(2, |g| g as i64);
    let tz = facts.timezone;
    let diff = facts.now - timestamp;
    let zone = opt(options, "timezone");
    Some(match format.as_str() {
        "raw time ago" => format_diff(tz, timestamp, facts.now, granularity, true),
        "time ago" => placeholder_text(
            "%time ago",
            &format_diff(tz, timestamp, facts.now, granularity, true),
        ),
        "raw time hence" => format_diff(tz, facts.now, timestamp, granularity, true),
        "time hence" => placeholder_text(
            "%time hence",
            &format_diff(tz, facts.now, timestamp, granularity, true),
        ),
        "raw time span" => format!(
            "{}{}",
            if diff < 0 { "-" } else { "" },
            format_diff(tz, timestamp, facts.now, granularity, false)
        ),
        "inverse time span" => format!(
            "{}{}",
            if diff > 0 { "-" } else { "" },
            format_diff(tz, timestamp, facts.now, granularity, false)
        ),
        "time span" => {
            let time = format_diff(tz, timestamp, facts.now, granularity, false);
            placeholder_text(if diff < 0 { "%time hence" } else { "%time ago" }, &time)
        }
        "custom" => escape(&(facts.format)(timestamp, "custom", &custom, &zone)),
        other => escape(&(facts.format)(timestamp, other, "", &zone)),
    })
}

/// `NumericField::render()`: `round()` and `number_format()` with the
/// precision (the decimals of the value unless `set_precision`), the plural
/// format, prefix and suffix.
#[must_use]
pub fn numeric(options: &PhpArray, value: Option<&str>) -> String {
    let raw = value.unwrap_or("");
    if php::truthy(options, "hide_empty")
        && rupal_render::markup::php_empty_str(raw)
        && (value.is_none() || php::truthy(options, "empty_zero"))
    {
        return String::new();
    }
    let raw = if value.is_none() { "0" } else { raw };
    let precision = if php::truthy(options, "set_precision") {
        usize::try_from(rupal_typed_data::php::to_int(
            options.get("precision").unwrap_or(&Value::Null),
        ))
        .unwrap_or(0)
    } else {
        match raw.find('.') {
            Some(i) if i > 0 => raw.len() - i - 1,
            _ => 0,
        }
    };
    let n: f64 = raw.trim().parse().unwrap_or(0.0);
    if php::truthy(options, "empty_zero") && n == 0.0 {
        return String::new();
    }
    // NumericField::defineOptions(): `.` and `,` unless stored.
    let or = |key: &str, default: &str| match options.get(key) {
        Some(v) => php::to_str(v),
        None => default.to_owned(),
    };
    let formatted = number_format(n, precision, &or("decimal", "."), &or("separator", ","));
    let formatted = if php::truthy(options, "format_plural") {
        // PluralTranslatableMarkup::createFromTranslatedString().
        let template = opt(options, "format_plural_string");
        let form = rupal_string_translation::plural_form_of(
            formatted.parse::<f64>().unwrap_or(n),
            &template,
            None,
        );
        form.replace("@count", &formatted)
    } else {
        formatted
    };
    format!(
        "{}{}{}",
        xss_admin(&opt(options, "prefix")),
        escape(&formatted),
        xss_admin(&opt(options, "suffix"))
    )
}

/// PHP `number_format()`.
#[must_use]
pub fn number_format(n: f64, decimals: usize, point: &str, separator: &str) -> String {
    let s = format!("{:.*}", decimals, n.abs());
    let (int_part, frac) = match s.split_once('.') {
        Some((i, f)) => (i.to_owned(), Some(f.to_owned())),
        None => (s, None),
    };
    let mut grouped = String::new();
    for (i, c) in int_part.chars().enumerate() {
        if i > 0 && (int_part.len() - i) % 3 == 0 {
            grouped.push_str(separator);
        }
        grouped.push(c);
    }
    let sign = if n < 0.0 && s_is_nonzero(&grouped, frac.as_deref()) {
        "-"
    } else {
        ""
    };
    match frac {
        Some(f) => format!("{sign}{grouped}{point}{f}"),
        None => format!("{sign}{grouped}"),
    }
}

fn s_is_nonzero(int_part: &str, frac: Option<&str>) -> bool {
    int_part.chars().any(|c| c.is_ascii_digit() && c != '0')
        || frac.is_some_and(|f| f.chars().any(|c| c != '0'))
}

/// The output of the `url` field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UrlOutput {
    /// `display_as_link`: the escaped text and the user input path
    /// (`/` + the value).
    Link {
        /// The link text (escaped).
        text: String,
        /// `Url::fromUserInput()` input.
        path: String,
    },
    /// The value as text (dangerous protocols stripped, escaped).
    Text(String),
}

/// `Url::render()`.
#[must_use]
pub fn url(options: &PhpArray, value: Option<&str>) -> UrlOutput {
    let value = value.unwrap_or("");
    if options
        .get("display_as_link")
        .is_none_or(rupal_typed_data::php::to_bool)
    {
        UrlOutput::Link {
            text: escape(value),
            path: format!("/{value}"),
        }
    } else {
        UrlOutput::Text(escape(
            &rupal_component::url_helper::strip_dangerous_protocols(
                value,
                &rupal_routing::default_filter_protocols(),
            ),
        ))
    }
}

/// `Markup::render()`: the text (without `<!--break-->`) and the format,
/// `None` for an empty value.
#[must_use]
pub fn markup(value: Option<&str>, format: &str) -> Option<(String, String)> {
    let v = value.filter(|v| !rupal_render::markup::php_empty_str(v))?;
    Some((v.replace("<!--break-->", ""), format.to_owned()))
}

/// `Custom::render()`: the rewrite text through `Xss::filterAdmin()` (the
/// `{{ field }}` tokens are replaced by the row renderer).
#[must_use]
pub fn custom(options: &PhpArray) -> String {
    let alter = php::arr(options, "alter");
    xss_admin(&opt(&alter, "text"))
}

/// `LinkBase::renderLink()`: the `text` option (escaped) or the plugin's
/// default label (`view`, `edit`, `delete`).
#[must_use]
pub fn link_text(plugin_id: &str, options: &PhpArray) -> String {
    let text = opt(options, "text");
    if !text.is_empty() {
        return escape(&text);
    }
    translate(match plugin_id {
        "entity_link_edit" => "edit",
        "entity_link_delete" => "delete",
        _ => "view",
    })
}

/// `isValueEmpty($value, $empty_zero, $no_skip_empty)`.
#[must_use]
pub fn is_value_empty(value: Option<&str>, empty_zero: bool, no_skip_empty: bool) -> bool {
    let Some(v) = value else {
        return true;
    };
    let empty = empty_zero || v != "0";
    if no_skip_empty {
        rupal_render::markup::php_empty_str(v) && empty
    } else {
        empty
    }
}

/// The end of `advancedRender()` for a single value: `renderText()`'s
/// empty checks (`hide_empty`, `hide_alter_empty`) and the `empty` text
/// ("No results text") of an empty output. `rendered` is the value of
/// `render()` (`None` for NULL); the result is the field's output text.
#[must_use]
pub fn finish(options: &PhpArray, rendered: Option<&str>) -> String {
    let empty_zero = php::truthy(options, "empty_zero");
    let hide_alter_empty = options
        .get("hide_alter_empty")
        .is_none_or(rupal_typed_data::php::to_bool);
    let value = rendered.unwrap_or("").to_owned();
    let no_rewrite_for_empty = hide_alter_empty && is_value_empty(rendered, empty_zero, true);
    let hidden = ((php::truthy(options, "hide_empty")
        && rupal_render::markup::php_empty_str(&value))
        || no_rewrite_for_empty)
        && is_value_empty(Some(&value), empty_zero, false);
    let value = if hidden { String::new() } else { value };
    if rupal_render::markup::php_empty_str(&value)
        && is_value_empty(Some(&value), empty_zero, false)
    {
        // renderText() of the empty phase: the `empty` text (its tokens are
        // not ported), unless it is empty and `hide_empty` is on.
        let text = xss_admin(&opt(options, "empty"));
        if php::truthy(options, "hide_empty") && rupal_render::markup::php_empty_str(&text) {
            return String::new();
        }
        return text;
    }
    value
}

/// What a simple field plugin renders for one row ([`output`]); the row
/// renderer turns it into a render array.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Output {
    /// HTML-safe text (`#markup`).
    Text(String),
    /// A link (`renderAsLink()`): the HTML-safe text and its target.
    Link {
        /// The link text.
        text: String,
        /// The target.
        target: Target,
    },
    /// `#type processed_text` (`markup`).
    Processed {
        /// The text.
        text: String,
        /// The text format ID.
        format: String,
    },
    /// The `dropbutton` field: the links of the other fields of the row.
    Dropbutton,
}

/// The target of a [`Output::Link`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// `Url::fromUserInput()` of a path (`url` field).
    UserPath(String),
    /// The row entity's link of an operation (`view`, `update`, `delete`;
    /// the edit and delete links carry the destination).
    Entity(&'static str),
}

/// The plugins that [`output`] renders.
#[must_use]
pub fn is_simple(plugin: FieldPlugin) -> bool {
    matches!(
        plugin,
        FieldPlugin::Boolean
            | FieldPlugin::Numeric
            | FieldPlugin::Standard
            | FieldPlugin::Date
            | FieldPlugin::Custom
            | FieldPlugin::Url
            | FieldPlugin::Markup
            | FieldPlugin::EntityLink
            | FieldPlugin::EntityLinkEdit
            | FieldPlugin::EntityLinkDelete
            | FieldPlugin::Dropbutton
    )
}

/// `advancedRender()` of the simple field plugins for one row: `value` is
/// the field's column (`$row->{$this->field_alias}`), `format` the format
/// column of a `markup` field, `access` the row entity's access of an
/// operation. `None` for the other plugins.
#[must_use]
pub fn output(
    field: &Field,
    value: Option<&str>,
    format: Option<&str>,
    facts: &DateFacts<'_>,
    access: &dyn Fn(&str) -> bool,
) -> Option<Output> {
    let o = &field.item.options;
    let text = |t: Option<&str>| Output::Text(finish(o, t));
    Some(match field.plugin {
        FieldPlugin::Boolean => text(Some(&boolean(o, value))),
        FieldPlugin::Numeric => text(Some(&numeric(o, value))),
        FieldPlugin::Standard => text(value.map(escape).as_deref()),
        FieldPlugin::Date => text(date(o, value, facts).as_deref()),
        FieldPlugin::Custom => text(Some(&custom(o))),
        FieldPlugin::Url => match url(o, value) {
            UrlOutput::Text(t) => text(Some(&t)),
            UrlOutput::Link { text: t, path } => {
                if is_value_empty(value, php::truthy(o, "empty_zero"), true) {
                    return Some(text(None));
                }
                Output::Link {
                    text: t,
                    target: Target::UserPath(path),
                }
            }
        },
        FieldPlugin::Markup => {
            let f = format
                .map(str::to_owned)
                .or_else(|| field.markup_format.clone())
                .unwrap_or_default();
            match markup(value, &f) {
                Some((t, f)) => Output::Processed { text: t, format: f },
                None => text(None),
            }
        }
        FieldPlugin::EntityLink | FieldPlugin::EntityLinkEdit | FieldPlugin::EntityLinkDelete => {
            let operation = match field.plugin {
                FieldPlugin::EntityLinkEdit => "update",
                FieldPlugin::EntityLinkDelete => "delete",
                _ => "view",
            };
            if !access(operation) {
                return Some(text(Some("")));
            }
            Output::Link {
                text: link_text(&field.item.plugin_id, o),
                target: Target::Entity(operation),
            }
        }
        FieldPlugin::Dropbutton => Output::Dropbutton,
        _ => return None,
    })
}

/// The text of rendered field HTML as the goldens compare it: tags
/// stripped, entities decoded, white space collapsed.
#[must_use]
pub fn plain_text(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut in_tag = false;
    for c in html.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            c if !in_tag => out.push(c),
            _ => {}
        }
    }
    rupal_component::html::decode_entities(&out)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options(pairs: &[(&str, &str)]) -> PhpArray {
        let mut a = PhpArray::new();
        for (k, v) in pairs {
            a.insert(*k, Value::str(v));
        }
        a
    }

    #[test]
    fn boolean_formats_like_php() {
        assert_eq!(boolean(&options(&[]), Some("1")), "Yes");
        assert_eq!(boolean(&options(&[]), None), "No");
        assert_eq!(boolean(&options(&[("not", "1")]), Some("1")), "No");
        assert_eq!(
            boolean(&options(&[("type", "unicode-yes-no")]), Some("0")),
            "✖"
        );
        assert_eq!(boolean(&options(&[("type", "boolean")]), Some("0")), "0");
        assert_eq!(
            boolean(
                &options(&[
                    ("type", "custom"),
                    ("type_custom_true", "<b>On</b><script>")
                ]),
                Some("1")
            ),
            "<b>On</b>"
        );
    }

    #[test]
    fn empty_values_take_the_empty_text() {
        let o = options(&[("empty", "Nothing")]);
        assert_eq!(finish(&o, None), "Nothing");
        assert_eq!(finish(&o, Some("")), "Nothing");
        // "0" is not empty unless `empty_zero`.
        assert_eq!(finish(&o, Some("0")), "0");
        let o = options(&[("empty", "Nothing"), ("empty_zero", "1")]);
        assert_eq!(finish(&o, Some("0")), "Nothing");
        assert_eq!(finish(&options(&[]), Some("x")), "x");
    }

    #[test]
    fn plain_text_strips_and_decodes() {
        assert_eq!(
            plain_text("<a href=\"/x\">Caf&eacute; &amp;\n <em>tea</em></a>"),
            "Café & tea"
        );
    }
}
