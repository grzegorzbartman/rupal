//! Form elements of entity forms: `datetime`
//! (`Drupal\Core\Datetime\Element\Datetime`), `entity_autocomplete`
//! (`Drupal\Core\Entity\Element\EntityAutocomplete`) and `language_select`
//! (`Drupal\Core\Render\Element\LanguageSelect`, without the language
//! module: no process callback, the element renders nothing).
//!
//! Differences from PHP that do not change the output:
//! - the `object` part of a `datetime` value is the Unix timestamp (PHP: a
//!   `DrupalDateTime` object); a widget's `#default_value` is
//!   `['__drupal_datetime' => <timestamp>]`;
//! - `entity_autocomplete` computes its `data-autocomplete-path` in its
//!   process callback (PHP: `processAutocomplete()` with the route
//!   `system.entity_autocomplete`); the selection settings key is the same
//!   HMAC as PHP ([`selection_settings_key`], computed by a `#process`
//!   callback of the entity forms, which know the hash salt); the
//!   settings go to the `entity_autocomplete` key/value collection in PHP
//!   format ([`crate::KeyValueWrite`], written after the build).

use rupal_component::datetime::{DateTimePlus, Settings};
use rupal_php_compat::{PhpArray, Value};

use crate::builder::{FormCallbacks, Input};
use crate::php::{self, get, set, to_str};

const DATETIME: &str = "Drupal\\Core\\Datetime\\Element\\Datetime";
const AUTOCOMPLETE: &str = "Drupal\\Core\\Entity\\Element\\EntityAutocomplete";
const LANGUAGE_SELECT: &str = "Drupal\\Core\\Render\\Element\\LanguageSelect";
/// The `#element_validate` callback of the daterange widgets' item element
/// (`DateRangeWidgetBase::validateStartEnd()`).
pub const DATERANGE_VALIDATE_START_END: &str =
    "Drupal\\datetime_range\\Plugin\\Field\\FieldWidget\\DateRangeWidgetBase::validateStartEnd";
/// The `key_value` collection of the selection settings of the
/// autocomplete elements, by selection settings key, in PHP format (the
/// element writes a missing row, `EntityAutocompleteController` reads it):
/// a PHP site and Rupal serve the autocomplete URLs of each other.
pub const SELECTION_SETTINGS_COLLECTION: &str = "entity_autocomplete";

/// The selection settings key: `Crypt::hmacBase64(serialize($settings) .
/// $target_type . $selection_handler, Settings::getHashSalt())`.
#[must_use]
pub fn selection_settings_key(settings: &Value, target: &str, handler: &str, salt: &str) -> String {
    let mut data = rupal_php_compat::serialize(settings);
    data.extend_from_slice(target.as_bytes());
    data.extend_from_slice(handler.as_bytes());
    rupal_component::crypt::hmac_base64(&data, salt.as_bytes())
}

/// The `key_value` row of an `entity_autocomplete` element that a Rupal
/// form renders as another element (the menu link form's `link` widget
/// is a textfield): PHP's element would have stored its selection
/// settings when the form was built. Nothing without
/// [`FormContext::key_value_conn`](crate::FormContext::key_value_conn).
///
/// # Errors
///
/// A database error.
pub async fn store_selection_settings(
    ctx: &crate::FormContext,
    settings: &Value,
    target: &str,
    handler: &str,
    salt: &str,
) -> crate::Result<()> {
    if let Some(conn) = &ctx.key_value_conn {
        let key = selection_settings_key(settings, target, handler, salt);
        rupal_keyvalue::set_php_if_missing(conn, SELECTION_SETTINGS_COLLECTION, &key, settings)
            .await?;
    }
    Ok(())
}

/// `element.editor:preRenderTextFormat` (registered by the page renderer:
/// it needs the `editor.editor.*` config).
pub const EDITOR_PRE_RENDER: &str = "element.editor:preRenderTextFormat";
const TEXT_FORMAT: &str = "Drupal\\filter\\Element\\TextFormat";

/// `html_date` and `html_time` date format patterns.
const HTML_DATE: &str = "Y-m-d";
const HTML_TIME: &str = "H:i:s";

fn arr(pairs: &[(&str, Value)]) -> PhpArray {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    a
}

fn callback(class: &str, method: &str) -> Value {
    let mut a = PhpArray::new();
    a.push(Value::str(class));
    a.push(Value::str(method));
    Value::Array(a)
}

fn callbacks(class: &str, methods: &[&str]) -> Value {
    let mut a = PhpArray::new();
    for m in methods {
        a.push(callback(class, m));
    }
    Value::Array(a)
}

/// The element info of the three types (PHP `getInfo()` + the
/// `#value_callback` of `ElementInfoManager`).
#[must_use]
pub fn element_info() -> Vec<(&'static str, PhpArray)> {
    let mut theme_wrappers = PhpArray::new();
    theme_wrappers.push(Value::str("datetime_wrapper"));
    let datetime = arr(&[
        ("#input", Value::Bool(true)),
        (
            "#element_validate",
            callbacks(DATETIME, &["validateDatetime"]),
        ),
        (
            "#process",
            callbacks(
                DATETIME,
                &["processDatetime", "processAjaxForm", "processGroup"],
            ),
        ),
        ("#pre_render", callbacks(DATETIME, &["preRenderGroup"])),
        ("#theme", Value::str("datetime_form")),
        ("#theme_wrappers", Value::Array(theme_wrappers)),
        ("#date_date_element", Value::str("date")),
        ("#date_date_callbacks", Value::Array(PhpArray::new())),
        ("#date_time_element", Value::str("time")),
        ("#date_time_callbacks", Value::Array(PhpArray::new())),
        ("#date_year_range", Value::str("1900:2050")),
        ("#date_increment", Value::Int(1)),
        ("#value_callback", callback(DATETIME, "valueCallback")),
    ]);
    let mut form_element = PhpArray::new();
    form_element.push(Value::str("form_element"));
    let autocomplete = arr(&[
        ("#input", Value::Bool(true)),
        ("#size", Value::Int(60)),
        ("#maxlength", Value::Int(128)),
        ("#autocomplete_route_name", Value::Bool(false)),
        (
            "#process",
            callbacks(
                AUTOCOMPLETE,
                &[
                    "processEntityAutocomplete",
                    "processAutocomplete",
                    "processAjaxForm",
                    "processPattern",
                    "processGroup",
                ],
            ),
        ),
        (
            "#pre_render",
            callbacks(AUTOCOMPLETE, &["preRenderTextfield", "preRenderGroup"]),
        ),
        ("#theme", Value::str("input__textfield")),
        ("#theme_wrappers", Value::Array(form_element)),
        ("#target_type", Value::Null),
        ("#selection_handler", Value::str("default")),
        ("#selection_settings", Value::Array(PhpArray::new())),
        ("#tags", Value::Bool(false)),
        ("#autocreate", Value::Null),
        ("#validate_reference", Value::Bool(true)),
        ("#process_default_value", Value::Bool(true)),
        (
            "#element_validate",
            callbacks(AUTOCOMPLETE, &["validateEntityAutocomplete"]),
        ),
        ("#value_callback", callback(AUTOCOMPLETE, "valueCallback")),
    ]);
    let language = arr(&[
        ("#input", Value::Bool(true)),
        ("#default_value", Value::str("und")),
        (
            "#value_callback",
            callback(LANGUAGE_SELECT, "valueCallback"),
        ),
    ]);
    vec![
        ("datetime", datetime),
        ("datelist", crate::datelist::element_info()),
        ("entity_autocomplete", autocomplete),
        ("language_select", language),
        (
            "text_format",
            arr(&[
                ("#process", callbacks(TEXT_FORMAT, &["processFormat"])),
                ("#pre_render", {
                    let mut l = PhpArray::new();
                    l.push(Value::str(EDITOR_PRE_RENDER));
                    Value::Array(l)
                }),
                ("#base_type", Value::str("textarea")),
                ("#theme_wrappers", {
                    let mut w = PhpArray::new();
                    w.push(Value::str("text_format_wrapper"));
                    Value::Array(w)
                }),
            ]),
        ),
    ]
}

/// Registers the element info.
pub fn register_info(info: &mut rupal_render::ElementInfoManager) {
    for (name, data) in element_info() {
        info.register(name, data);
    }
}

pub(crate) fn timezone_of(el: &PhpArray) -> String {
    match get(el, "#date_timezone").map(to_str) {
        Some(tz) if !tz.is_empty() => tz,
        _ => "UTC".into(),
    }
}

/// A date in the element's time zone, formatted (PHP `$date->format()`).
pub(crate) fn format_ts(ts: i64, tz: &str, format: &str) -> String {
    DateTimePlus::create_from_timestamp(ts, Some(tz), &Settings::default())
        .ok()
        .and_then(|d| d.format(format))
        .unwrap_or_default()
}

/// `DrupalDateTime::createFromFormat()` as a timestamp.
pub(crate) fn parse_ts(format: &str, input: &str, tz: &str) -> Option<i64> {
    let d = DateTimePlus::create_from_format(format, input, Some(tz), &Settings::default()).ok()?;
    if d.has_errors() {
        return None;
    }
    d.timestamp()
}

/// `DateElementBase::datetimeRangeYears($string, $date)`: absolute years
/// (`1900`), years relative to the current year (`-3`, `+5`) else the
/// current year, swapped when reversed, stretched to the year of the value
/// (`value_ts`). The current year is the year of `now` in `tz`.
pub(crate) fn range_years(range: &str, value_ts: Option<i64>, now: i64, tz: &str) -> (i64, i64) {
    let this_year: i64 = format_ts(now, tz, "Y").parse().unwrap_or(1970);
    let mut parts = range.splitn(2, ':');
    let one = |p: Option<&str>| -> i64 {
        let s = p.unwrap_or("");
        // `@^[0-9]{1,4}@`: the leading digits (PHP keeps the string; its
        // numeric value is the leading digits).
        let digits: String = s.chars().take_while(char::is_ascii_digit).collect();
        if !digits.is_empty() {
            return digits.parse().unwrap_or(this_year);
        }
        // `@[\+|\-][0-9]{1,4}@` anywhere: this year plus the match.
        let b = s.as_bytes();
        for i in 0..b.len() {
            if matches!(b[i], b'+' | b'-' | b'|') {
                let d: String = s[i + 1..]
                    .chars()
                    .take_while(char::is_ascii_digit)
                    .take(4)
                    .collect();
                if !d.is_empty() {
                    let n: i64 = d.parse().unwrap_or(0);
                    return if b[i] == b'-' {
                        this_year - n
                    } else {
                        this_year + n
                    };
                }
            }
        }
        this_year
    };
    let mut min = one(parts.next());
    let mut max = one(parts.next());
    if min > max {
        std::mem::swap(&mut min, &mut max);
    }
    if let Some(ts) = value_ts {
        let year: i64 = format_ts(ts, tz, "Y").parse().unwrap_or(min);
        if year != 0 {
            min = min.min(year);
            max = max.max(year);
        }
    }
    (min, max)
}

/// The current Unix time (`new DrupalDateTime()`).
pub(crate) fn now_ts() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0))
}

/// `DrupalDateTime::createFromArray(['year' => $year], $timezone)` as a
/// timestamp: January 1 of the year, 00:00:00 in `tz`.
pub(crate) fn year_start_ts(year: i64, tz: &str) -> Option<i64> {
    parse_ts("Y-m-d H:i:s", &format!("{year:04}-01-01 00:00:00"), tz)
}

/// `DateElementBase::getElementTitle($element, $complete_form)`: the
/// element's `#title`, else its parent's (kept by the validation walk in
/// [`crate::FormState::validation_parent_title`]).
pub(crate) fn element_title(el: &PhpArray, state: &crate::FormState) -> Value {
    match get(el, "#title") {
        Some(t) if !rupal_render::markup::php_empty(t) => t.clone(),
        _ => match &state.validation_parent_title {
            Some(t) if !rupal_render::markup::php_empty(t) => t.clone(),
            _ => Value::str(""),
        },
    }
}

/// `#date_date_element` / `#date_time_element` of a datetime element (the
/// element info defaults: `date`, `time`).
fn element_kind(el: &PhpArray, key: &str) -> String {
    get(el, key).map(to_str).unwrap_or_else(|| {
        if key == "#date_time_element" {
            "time".into()
        } else {
            "date".into()
        }
    })
}

pub(crate) fn object_ts(value: &Value) -> Option<i64> {
    match value {
        Value::Array(a) => match a.get("object") {
            Some(Value::Int(i)) => Some(*i),
            _ => None,
        },
        _ => None,
    }
}

/// PHP `empty()` of a string (`''` and `'0'`).
pub(crate) fn php_empty_str(s: &str) -> bool {
    s.is_empty() || s == "0"
}

/// Registers the callbacks.
pub fn register(c: &mut FormCallbacks) {
    crate::datelist::register(c);
    c.value(&format!("{DATETIME}::valueCallback"), |el, input, _| {
        if !el.contains_key("#date_timezone") {
            el.insert("#date_timezone", Value::str("UTC"));
        }
        let tz = timezone_of(el);
        Some(match input {
            Input::Value(v) => {
                let field = |k: &str| match v {
                    Value::Array(a) => a.get(k).map(to_str).unwrap_or_default(),
                    _ => String::new(),
                };
                // `#date_date_element` / `#date_time_element` `none`: no
                // input and no format for that part (a date-only element).
                let has_date = element_kind(el, "#date_date_element") != "none";
                let has_time = element_kind(el, "#date_time_element") != "none";
                let date = if has_date {
                    field("date")
                } else {
                    String::new()
                };
                let mut time = if has_time {
                    field("time")
                } else {
                    String::new()
                };
                if time.len() == 5 {
                    time.push_str(":00");
                }
                let format = format!(
                    "{} {}",
                    if has_date { HTML_DATE } else { "" },
                    if has_time { HTML_TIME } else { "" }
                );
                let text = format!("{date} {time}");
                let object =
                    parse_ts(format.trim(), text.trim(), &tz).map_or(Value::Null, Value::Int);
                Value::Array(arr(&[
                    ("date", Value::str(&date)),
                    ("time", Value::str(&time)),
                    ("object", object),
                ]))
            }
            Input::None => match get(el, "#default_value") {
                Some(Value::Array(d)) if d.contains_key("__drupal_datetime") => {
                    let ts = d.get("__drupal_datetime").map_or(0, rupal_typed_data_int);
                    Value::Array(arr(&[
                        ("date", Value::str(&format_ts(ts, &tz, HTML_DATE))),
                        ("time", Value::str(&format_ts(ts, &tz, HTML_TIME))),
                        ("object", Value::Int(ts)),
                    ]))
                }
                _ => Value::Array(arr(&[
                    ("date", Value::str("")),
                    ("time", Value::str("")),
                    ("object", Value::Null),
                ])),
            },
        })
    });
    c.process(&format!("{DATETIME}::processDatetime"), |mut el, _, _| {
        if !el.contains_key("#date_date_format") {
            el.insert("#date_date_format", Value::str(HTML_DATE));
        }
        if !el.contains_key("#date_time_format") {
            el.insert("#date_time_format", Value::str(HTML_TIME));
        }
        let value = get(&el, "#value").cloned().unwrap_or(Value::Null);
        let ts = object_ts(&value);
        let tz = timezone_of(&el);
        set(&mut el, "#tree", Value::Bool(true));
        let attributes = php::arr(&el, "#attributes");
        let required = get(&el, "#required").cloned().unwrap_or(Value::Bool(false));
        let part = |k: &str| match &value {
            Value::Array(a) => a.get(k).map(to_str).unwrap_or_default(),
            _ => String::new(),
        };
        // Date.
        let date_value = ts.map_or_else(|| part("date"), |t| format_ts(t, &tz, HTML_DATE));
        let mut extra = arr(&[("type", Value::str("date"))]);
        if let Some(t) = ts {
            let range = get(&el, "#date_year_range").map(to_str).unwrap_or_default();
            let (min, max) = range_years(&range, Some(t), now_ts(), &tz);
            extra.insert("min", Value::str(&format!("{min:04}-01-01")));
            extra.insert("max", Value::str(&format!("{max:04}-12-31")));
        }
        let mut attrs = attributes.clone();
        for (k, v) in extra.iter() {
            if !attrs.contains_key(k.clone()) {
                attrs.insert(k.clone(), v.clone());
            }
        }
        let size = i64::try_from(part("date").len()).unwrap_or(0).max(12);
        let date = arr(&[
            ("#type", Value::str("date")),
            ("#title", crate::php::t("Date", &[])),
            ("#title_display", Value::str("invisible")),
            ("#value", Value::str(&date_value)),
            ("#attributes", Value::Array(attrs)),
            ("#required", required.clone()),
            ("#size", Value::Int(size)),
            ("#error_no_message", Value::Bool(true)),
            (
                "#date_date_format",
                get(&el, "#date_date_format")
                    .cloned()
                    .unwrap_or(Value::str(HTML_DATE)),
            ),
        ]);
        if element_kind(&el, "#date_date_element") != "none" {
            set(&mut el, "date", Value::Array(date));
        }
        if element_kind(&el, "#date_time_element") == "none" {
            return Ok(el);
        }
        // Time.
        let time_value = ts.map_or_else(|| part("time"), |t| format_ts(t, &tz, HTML_TIME));
        let mut attrs = attributes;
        let increment = get(&el, "#date_increment")
            .cloned()
            .unwrap_or(Value::Int(1));
        for (k, v) in [("type", Value::str("time")), ("step", increment)] {
            if !attrs.contains_key(k) {
                attrs.insert(k, v);
            }
        }
        let time = arr(&[
            ("#type", Value::str("date")),
            ("#title", crate::php::t("Time", &[])),
            ("#title_display", Value::str("invisible")),
            ("#value", Value::str(&time_value)),
            ("#attributes", Value::Array(attrs)),
            ("#required", required),
            ("#size", Value::Int(12)),
            ("#error_no_message", Value::Bool(true)),
        ]);
        set(&mut el, "time", Value::Array(time));
        Ok(el)
    });
    c.element_validate(&format!("{DATETIME}::validateDatetime"), |el, state, _| {
        let value = get(el, "#value").cloned().unwrap_or(Value::Null);
        let input_exists = state.value_key_exists(&php::parents(el));
        if !input_exists {
            return Ok(());
        }
        let part = |k: &str| match &value {
            Value::Array(a) => a.get(k).map(to_str).unwrap_or_default(),
            _ => String::new(),
        };
        let title = element_title(el, state);
        if php_empty_str(&part("date")) && php_empty_str(&part("time")) {
            if crate::php::truthy(el, "#required") {
                let message = match get(el, "#required_error") {
                    Some(m) => m.clone(),
                    None => crate::php::t("The %field date is required.", &[("%field", title)]),
                };
                state.set_error(el, message)?;
            } else {
                // An empty value.
                state.set_value_for_element(el, Value::Null);
            }
            return Ok(());
        }
        match object_ts(&value) {
            Some(ts) => {
                // The year range of the element.
                let tz = timezone_of(el);
                let range = get(el, "#date_year_range")
                    .map(to_str)
                    .unwrap_or_else(|| "1900:2050".into());
                let (min_year, max_year) = range_years(&range, None, now_ts(), &tz);
                let min = year_start_ts(min_year, &tz);
                let max = year_start_ts(max_year + 1, &tz);
                if min.is_some_and(|m| ts < m) || max.is_some_and(|m| ts >= m) {
                    state.set_error(
                        el,
                        crate::php::t(
                            "The %field date is invalid. Date should be in the %min-%max year range.",
                            &[
                                ("%field", title),
                                ("%min", Value::Int(min_year)),
                                ("%max", Value::Int(max_year)),
                            ],
                        ),
                    )?;
                    return Ok(());
                }
                let mut v = match value {
                    Value::Array(a) => a,
                    _ => PhpArray::new(),
                };
                v.insert("object", Value::Int(ts));
                state.set_value_for_element(el, Value::Array(v));
            }
            None => {
                state.set_error(
                    el,
                    crate::php::t(
                        "The %field date is invalid. Enter a date in the correct format.",
                        &[("%field", title)],
                    ),
                )?;
            }
        }
        Ok(())
    });
    // DateRangeWidgetBase::validateStartEnd() (`#element_validate` of the
    // item element of the daterange widgets): the end may not be before the
    // start. The children were validated first; their `object` is the
    // timestamp.
    c.element_validate(DATERANGE_VALIDATE_START_END, |el, state, _| {
        let object = |child: &str| match get(el, child) {
            Some(Value::Array(c)) => get(c, "#value").and_then(object_ts),
            _ => None,
        };
        if let (Some(start), Some(end)) = (object("value"), object("end_value"))
            && end < start
        {
            let title = get(el, "#title").map(to_str).unwrap_or_default();
            state.set_error(
                el,
                crate::php::t(
                    "The @title end date cannot be before the start date",
                    &[("@title", Value::str(&title))],
                ),
            )?;
        }
        Ok(())
    });
    c.value(&format!("{AUTOCOMPLETE}::valueCallback"), |el, input, _| {
        match input {
            Input::Value(v) => Some(v.clone()),
            // The widget gives the default value as the label text already.
            Input::None => get(el, "#default_value")
                .filter(|v| !matches!(v, Value::Null))
                .cloned(),
        }
    });
    c.process(
        &format!("{AUTOCOMPLETE}::processEntityAutocomplete"),
        |mut el, _, build| {
            let target_type = get(&el, "#target_type").map(to_str).unwrap_or_default();
            let handler = get(&el, "#selection_handler")
                .map(to_str)
                .unwrap_or_else(|| "default".into());
            let key = get(&el, "#selection_settings_key")
                .map(to_str)
                .unwrap_or_default();
            set(
                &mut el,
                "#autocomplete_route_name",
                Value::str("system.entity_autocomplete"),
            );
            set(
                &mut el,
                "#autocomplete_route_parameters",
                Value::Array(arr(&[
                    ("target_type", Value::str(&target_type)),
                    ("selection_handler", Value::str(&handler)),
                    ("selection_settings_key", Value::str(&key)),
                ])),
            );
            // processAutocomplete() with the route (access: the route has
            // `_access: TRUE`).
            let enc = |x: &str| rupal_component::php::rawurlencode(x.as_bytes());
            let mut path = format!(
                "/entity_reference_autocomplete/{}/{}/{}",
                enc(&target_type),
                enc(&handler),
                enc(&key)
            );
            let query = match get(&el, "#autocomplete_query_parameters") {
                Some(Value::Array(q)) => q.clone(),
                _ => PhpArray::new(),
            };
            // The route's URL through the request's generator (the language
            // prefix of the outbound path processors).
            let generated = build.url.generate(&rupal_routing::Url::from_route(
                "system.entity_autocomplete",
                arr(&[
                    ("target_type", Value::str(&target_type)),
                    ("selection_handler", Value::str(&handler)),
                    ("selection_settings_key", Value::str(&key)),
                ]),
                if query.is_empty() {
                    PhpArray::new()
                } else {
                    arr(&[("query", Value::Array(query.clone()))])
                },
            ));
            if let Some(g) = generated {
                path = g;
            } else if let Some(Value::Array(q)) = get(&el, "#autocomplete_query_parameters") {
                let pairs: Vec<String> = q
                    .iter()
                    .map(|(k, v)| {
                        format!(
                            "{}={}",
                            rupal_component::php::rawurlencode(php::key_str(k).as_bytes()),
                            rupal_component::php::rawurlencode(to_str(v).as_bytes())
                        )
                    })
                    .collect();
                if !pairs.is_empty() {
                    path.push('?');
                    path.push_str(&pairs.join("&"));
                }
            }
            php::push(
                php::arr_mut(&mut el, "#attributes"),
                "class",
                Value::str("form-autocomplete"),
            );
            php::arr_mut(&mut el, "#attributes")
                .insert("data-autocomplete-path", Value::str(&path));
            php::push(
                php::arr_mut(&mut el, "#attached"),
                "library",
                Value::str(rupal_template::library_map::core::DRUPAL_AUTOCOMPLETE),
            );
            Ok(el)
        },
    );
    c.element_validate(
        &format!("{AUTOCOMPLETE}::validateEntityAutocomplete"),
        |el, state, _| {
            validate_entity_autocomplete(el, state)?;
            Ok(())
        },
    );
    c.process(&format!("{TEXT_FORMAT}::processFormat"), |el, _, _| {
        Ok(process_format(el))
    });
    c.value(
        &format!("{LANGUAGE_SELECT}::valueCallback"),
        |el, input, _| match input {
            Input::Value(v) => Some(v.clone()),
            Input::None => get(el, "#default_value").cloned(),
        },
    );
}

/// `Tags::explode()`: comma-separated tags, `"..."` quoting with `""`.
#[must_use]
pub fn tags_explode(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                cur.push('"');
                chars.next();
            }
            '"' => quoted = !quoted,
            ',' if !quoted => out.push(std::mem::take(&mut cur)),
            c => cur.push(c),
        }
    }
    out.push(cur);
    out.into_iter()
        .map(|t| t.trim().to_owned())
        .filter(|t| !t.is_empty())
        .collect()
}

/// `getPluralLabel()` of the core entity types an autocomplete targets.
fn plural_label(entity_type: &str) -> &'static str {
    match entity_type {
        "taxonomy_term" => "taxonomy terms",
        "user" => "users",
        "node" => "content items",
        "file" => "files",
        "block_content" => "content blocks",
        _ => "entities",
    }
}

/// `EntityAutocomplete::extractEntityIdFromAutocompleteInput()`.
fn extract_id(input: &str) -> Option<String> {
    input
        .trim_end()
        .strip_suffix(')')
        .and_then(|s| s.rsplit_once(" ("))
        .map(|(_, id)| id.to_owned())
        .filter(|id| !id.is_empty())
}

/// An entity ID as PHP has it: an integer key for a numeric ID.
fn id_value(id: &str) -> Value {
    id.parse::<i64>()
        .map_or_else(|_| Value::str(id), Value::Int)
}

/// `EntityAutocomplete::matchEntityByTitle()`: the ID of the one entity
/// whose label is `input` (`getReferenceableEntities($input, '=', 6)`:
/// case-insensitive, at most 6), else a form error ("There are no ..." only
/// when `strict`: no autocreate) and `None`.
fn match_entity_by_title(
    el: &PhpArray,
    state: &mut crate::state::FormState,
    candidates: &[(String, Value)],
    input: &str,
    target_type: &str,
    strict: bool,
) -> crate::Result<Option<Value>> {
    let needle = input.to_lowercase();
    let entities: Vec<(&str, Value)> = candidates
        .iter()
        .filter(|(l, _)| l.to_lowercase() == needle)
        .take(6)
        .map(|(l, id)| (l.as_str(), id_value(&to_str(id))))
        .collect();
    let plural = Value::str(plural_label(target_type));
    match entities.as_slice() {
        [] => {
            if strict {
                state.set_error(
                    el,
                    crate::php::t(
                        "There are no @entity_type_plural matching \"%value\".",
                        &[
                            ("%value", Value::str(input)),
                            ("@value", Value::str(input)),
                            ("@entity_type_plural", plural),
                        ],
                    ),
                )?;
            }
            Ok(None)
        }
        [(_, id)] => Ok(Some(id.clone())),
        [(_, first), ..] if entities.len() > 5 => {
            state.set_error(
                el,
                crate::php::t(
                    "Many @entity_type_plural are called %value. Specify the one you want by appending the id in parentheses, like \"@value (@id)\".",
                    &[
                        ("%value", Value::str(input)),
                        ("@value", Value::str(input)),
                        ("@entity_type_plural", plural),
                        ("@id", first.clone()),
                    ],
                ),
            )?;
            Ok(None)
        }
        [.., (_, last)] => {
            // `Html::escape()`d labels (getReferenceableEntities()); the
            // strip_tags() after it finds no tag in escaped text.
            let multiples: Vec<String> = entities
                .iter()
                .map(|(l, id)| format!("{} ({})", rupal_component::html::escape(l), to_str(id)))
                .collect();
            state.set_error(
                el,
                crate::php::t(
                    "Multiple @entity_type_plural match this reference; \"%multiple\". Specify the one you want by appending the id in parentheses, like \"@value (@id)\".",
                    &[
                        ("%multiple", Value::str(&multiples.join("\", \""))),
                        ("%value", Value::str(input)),
                        ("@value", Value::str(input)),
                        ("@entity_type_plural", plural),
                        ("@id", last.clone()),
                    ],
                ),
            )?;
            Ok(None)
        }
    }
}

/// `EntityAutocomplete::validateEntityAutocomplete()`. Label matching uses
/// `#rupal_candidates` (`[[label, id], ...]` of the target bundles, read
/// by the caller: the callback has no database); autocreated entities are
/// `['entity' => ['__autocreate' => TRUE, 'bundle', 'label', 'uid']]`.
fn validate_entity_autocomplete(
    el: &mut PhpArray,
    state: &mut crate::state::FormState,
) -> crate::Result<()> {
    let input = get(el, "#value").map(to_str).unwrap_or_default();
    if input.trim().is_empty() {
        state.set_value_for_element(el, Value::Null);
        return Ok(());
    }
    let tags = crate::php::truthy(el, "#tags");
    let autocreate = match get(el, "#autocreate") {
        Some(Value::Array(a)) if !a.is_empty() => Some(a.clone()),
        _ => None,
    };
    let candidates: Vec<(String, Value)> = match get(el, "#rupal_candidates") {
        Some(Value::Array(c)) => c
            .iter()
            .filter_map(|(_, v)| match v {
                Value::Array(pair) => Some((
                    pair.get(0).map(to_str).unwrap_or_default(),
                    pair.get(1).cloned().unwrap_or(Value::Null),
                )),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    };
    let inputs = if tags {
        tags_explode(&input)
    } else {
        vec![input.clone()]
    };
    let target_type = get(el, "#target_type").map(to_str).unwrap_or_default();
    let mut values = PhpArray::new();
    for one in inputs {
        let id = match extract_id(&one) {
            Some(id) => Some(id_value(&id)),
            // Try to get a match from the input string when the user did
            // not use the autocomplete but filled in a value manually.
            None => match_entity_by_title(
                el,
                state,
                &candidates,
                &one,
                &target_type,
                autocreate.is_none(),
            )?,
        };
        let mut item = PhpArray::new();
        match (id, &autocreate) {
            (Some(id), _) => {
                item.insert("target_id", id);
            }
            (None, Some(a)) => {
                let mut e = a.clone();
                e.insert("__autocreate", Value::Bool(true));
                e.insert("label", Value::str(&one));
                item.insert("entity", Value::Array(e));
            }
            (None, None) => continue,
        }
        values.push(Value::Array(item));
    }
    let value = if tags {
        if values.is_empty() {
            Value::Null
        } else {
            Value::Array(values)
        }
    } else {
        match values.iter().last().map(|(_, v)| v.clone()) {
            Some(Value::Array(last)) => match last.get("target_id") {
                Some(id) => id.clone(),
                None => Value::Array(last),
            },
            _ => Value::Null,
        }
    };
    state.set_value_for_element(el, value);
    Ok(())
}

/// `TextFormat::processFormat()` with the formats of the user in
/// `#rupal_formats` (ID => label, by weight; the fallback format already
/// removed by the caller when PHP removes it).
fn process_format(mut el: PhpArray) -> PhpArray {
    const NOT_COPIED: &[&str] = &[
        "#parents",
        "#id",
        "#name",
        "#process",
        "#pre_render",
        "#config_target",
        "#description",
        "#weight",
        "#prefix",
        "#suffix",
        "#attached",
        "#processed",
        "#theme_wrappers",
    ];
    set(&mut el, "#tree", Value::Bool(true));
    el.remove("value");
    let mut value = PhpArray::new();
    for (k, v) in el.iter() {
        let key = crate::php::key_str(k);
        if key.starts_with('#') && !NOT_COPIED.contains(&key.as_str()) && key != "#rupal_formats" {
            value.insert(k.clone(), v.clone());
        }
    }
    let base = get(&el, "#base_type")
        .map(to_str)
        .unwrap_or_else(|| "textarea".into());
    value.insert("#type", Value::str(&base));
    value.remove("#defaults_loaded");
    if !value.contains_key("#default_value") {
        value.insert("#default_value", Value::str(""));
    }
    crate::php::push(
        crate::php::arr_mut(&mut el, "#attached"),
        "library",
        Value::str("filter/drupal.filter"),
    );
    let formats = crate::php::arr(&el, "#rupal_formats");
    if !isset_format(&el)
        && let Some((k, _)) = formats.iter().next()
    {
        el.insert("#format", Value::str(&crate::php::key_str(k)));
    }
    let mut container = arr(&[
        ("#type", Value::str("container")),
        ("#theme_wrappers", {
            let mut w = PhpArray::new();
            w.push(Value::str("container__text_format_filter_wrapper"));
            Value::Array(w)
        }),
        (
            "#attributes",
            Value::Array(arr(&[("class", {
                let mut c = PhpArray::new();
                c.push(Value::str("js-filter-wrapper"));
                Value::Array(c)
            })])),
        ),
    ]);
    let mut guidelines = arr(&[
        ("#type", Value::str("container")),
        (
            "#attributes",
            Value::Array(arr(&[("class", {
                let mut c = PhpArray::new();
                c.push(Value::str("js-filter-guidelines"));
                Value::Array(c)
            })])),
        ),
        ("#theme_wrappers", {
            let mut w = PhpArray::new();
            w.push(Value::str("container__text_format_filter_guidelines"));
            Value::Array(w)
        }),
        ("#weight", Value::Int(20)),
    ]);
    for (k, label) in formats.iter() {
        guidelines.insert(
            k.clone(),
            Value::Array(arr(&[
                ("#theme", Value::str("filter_guidelines")),
                // The FilterFormat object as the facts its templates read.
                (
                    "#format",
                    Value::Array(arr(&[
                        ("id", Value::str(&crate::php::key_str(k))),
                        ("label", label.clone()),
                    ])),
                ),
            ])),
        );
    }
    container.insert("guidelines", Value::Array(guidelines));
    let mut parents = crate::php::arr(&el, "#parents");
    parents.push(Value::str("format"));
    container.insert(
        "format",
        Value::Array(arr(&[
            ("#type", Value::str("select")),
            ("#title", crate::php::t("Text format", &[])),
            ("#options", Value::Array(formats.clone())),
            (
                "#default_value",
                get(&el, "#format").cloned().unwrap_or(Value::Null),
            ),
            ("#access", Value::Bool(formats.len() > 1)),
            ("#weight", Value::Int(10)),
            (
                "#attributes",
                Value::Array(arr(&[("class", {
                    let mut c = PhpArray::new();
                    c.push(Value::str("js-filter-list"));
                    Value::Array(c)
                })])),
            ),
            ("#parents", Value::Array(parents)),
        ])),
    );
    el.insert("value", Value::Array(value));
    el.insert("format", Value::Array(container));
    el
}

fn isset_format(el: &PhpArray) -> bool {
    get(el, "#format").is_some_and(|v| !matches!(v, Value::Null))
}

pub(crate) fn rupal_typed_data_int(v: &Value) -> i64 {
    match v {
        Value::Int(i) => *i,
        other => to_str(other).parse().unwrap_or(0),
    }
}

/// The name of the [`process_states`] pre-render callback.
pub const PROCESS_STATES: &str = "Drupal\\Core\\Form\\FormHelper::processStates";

/// [`process_states`] as a pre-render callback: the form builder appends it
/// to `#pre_render` of an element with `#states`, so it runs after the
/// element's own pre-render callbacks like `Renderer::doRender()`.
#[must_use]
pub fn process_states_pre_render(mut el: PhpArray) -> PhpArray {
    process_states(&mut el);
    el
}

/// `FormHelper::processStates()`: `data-drupal-states` (on
/// `#wrapper_attributes` for `item` elements) and the `core/drupal.states`
/// library.
pub fn process_states(el: &mut PhpArray) {
    let Some(states) = get(el, "#states").cloned() else {
        return;
    };
    php::push(
        php::arr_mut(el, "#attached"),
        "library",
        Value::str(rupal_template::library_map::core::DRUPAL_STATES),
    );
    let key = if get(el, "#type").map(to_str).as_deref() == Some("item") {
        "#wrapper_attributes"
    } else {
        "#attributes"
    };
    php::arr_mut(el, key).insert("data-drupal-states", Value::str(&json_encode(&states)));
}

/// `Json::encode()`: `json_encode()` with `JSON_HEX_TAG | JSON_HEX_APOS |
/// JSON_HEX_AMP | JSON_HEX_QUOT` (slashes and non-ASCII escaped).
#[must_use]
pub fn json_encode(v: &Value) -> String {
    fn string(out: &mut String, s: &str) {
        out.push('"');
        for c in s.chars() {
            match c {
                '"' => out.push_str("\\u0022"),
                '\'' => out.push_str("\\u0027"),
                '<' => out.push_str("\\u003C"),
                '>' => out.push_str("\\u003E"),
                '&' => out.push_str("\\u0026"),
                '\\' => out.push_str("\\\\"),
                '/' => out.push_str("\\/"),
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                '\t' => out.push_str("\\t"),
                c if (c as u32) < 0x20 || (c as u32) > 0x7e => {
                    let mut buf = [0u16; 2];
                    for u in c.encode_utf16(&mut buf) {
                        out.push_str(&format!("\\u{u:04x}"));
                    }
                }
                c => out.push(c),
            }
        }
        out.push('"');
    }
    fn walk(out: &mut String, v: &Value) {
        match v {
            Value::Null => out.push_str("null"),
            Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            Value::Int(i) => out.push_str(&i.to_string()),
            Value::Float(f) => out.push_str(&f.to_string()),
            Value::Array(a) => {
                let is_list = a.iter().enumerate().all(|(n, (k, _))| {
                    matches!(k, rupal_php_compat::ArrayKey::Int(i) if usize::try_from(*i).ok() == Some(n))
                });
                if a.is_empty() {
                    out.push_str("[]");
                } else if is_list {
                    out.push('[');
                    for (n, (_, x)) in a.iter().enumerate() {
                        if n > 0 {
                            out.push(',');
                        }
                        walk(out, x);
                    }
                    out.push(']');
                } else {
                    out.push('{');
                    for (n, (k, x)) in a.iter().enumerate() {
                        if n > 0 {
                            out.push(',');
                        }
                        string(out, &php::key_str(k));
                        out.push(':');
                        walk(out, x);
                    }
                    out.push('}');
                }
            }
            other => string(out, &to_str(other)),
        }
    }
    let mut out = String::new();
    walk(&mut out, v);
    out
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn tags_like_php() {
        assert_eq!(
            tags_explode("a, b ,\"c, d\",, \"e \"\"f\"\"\""),
            vec!["a", "b", "c, d", "e \"f\""]
        );
    }

    /// An `entity_autocomplete` element of a term reference with `value`
    /// typed and the terms Rust (1), Release (2), Go (3), go (4).
    fn autocomplete(value: &str, tags: bool, autocreate: bool) -> PhpArray {
        let mut candidates = PhpArray::new();
        for (label, id) in [("Rust", "1"), ("Release", "2"), ("Go", "3"), ("go", "4")] {
            let mut pair = PhpArray::new();
            pair.push(Value::str(label));
            pair.push(Value::str(id));
            candidates.push(Value::Array(pair));
        }
        let mut el = PhpArray::new();
        el.insert("#value", Value::str(value));
        el.insert("#target_type", Value::str("taxonomy_term"));
        el.insert("#tags", Value::Bool(tags));
        el.insert("#parents", php::list(&["field_tags", "1", "target_id"]));
        el.insert("#rupal_candidates", Value::Array(candidates));
        if autocreate {
            let mut a = PhpArray::new();
            a.insert("bundle", Value::str("tags"));
            a.insert("uid", Value::Int(1));
            el.insert("#autocreate", Value::Array(a));
        }
        el
    }

    fn validated(value: &str, tags: bool, autocreate: bool) -> (Option<Value>, Vec<String>) {
        let mut el = autocomplete(value, tags, autocreate);
        let mut state = crate::state::FormState::new();
        validate_entity_autocomplete(&mut el, &mut state).unwrap();
        let v = php::arr(&php::arr(&state.values, "field_tags"), "1")
            .get("target_id")
            .cloned();
        let errors = state.errors.iter().map(|(_, m)| to_str(m)).collect();
        (v, errors)
    }

    /// `matchEntityByTitle()`: a typed label without "(id)" matches one
    /// entity case-insensitively (agent 13.8: "Rust" was refused).
    #[test]
    fn autocomplete_matches_a_unique_label_without_id() {
        assert_eq!(
            validated("Rust", false, false),
            (Some(Value::Int(1)), vec![])
        );
        assert_eq!(
            validated("rust", false, true),
            (Some(Value::Int(1)), vec![])
        );
        assert_eq!(
            validated("Rust (1)", false, false),
            (Some(Value::Int(1)), vec![])
        );
        let (v, errors) = validated("Rust, release", true, false);
        assert!(errors.is_empty(), "{errors:?}");
        let Some(Value::Array(items)) = v else {
            panic!("tags value");
        };
        let ids: Vec<String> = items
            .iter()
            .map(|(_, i)| php::str_of(i.as_array().unwrap(), "target_id"))
            .collect();
        assert_eq!(ids, ["1", "2"]);
    }

    #[test]
    fn autocomplete_reports_no_and_multiple_matches_like_php() {
        assert_eq!(
            validated("Python", false, false),
            (
                Some(Value::Null),
                vec!["There are no taxonomy terms matching \"<em class=\"placeholder\">Python</em>\".".to_owned()]
            )
        );
        assert_eq!(
            validated("GO", false, false),
            (
                Some(Value::Null),
                vec!["Multiple taxonomy terms match this reference; \"<em class=\"placeholder\">Go (3)&quot;, &quot;go (4)</em>\". Specify the one you want by appending the id in parentheses, like \"GO (4)\".".to_owned()]
            )
        );
    }

    /// With `#autocreate` an unknown label becomes a new entity (no error);
    /// a known one is still matched.
    #[test]
    fn autocomplete_autocreates_unknown_labels() {
        let (v, errors) = validated("Python, Rust", true, true);
        assert!(errors.is_empty(), "{errors:?}");
        let Some(Value::Array(items)) = v else {
            panic!("tags value");
        };
        let first = items.get(0).and_then(Value::as_array).unwrap();
        let entity = php::arr(first, "entity");
        assert_eq!(php::str_of(&entity, "label"), "Python");
        assert_eq!(php::str_of(&entity, "bundle"), "tags");
        assert!(php::truthy(&entity, "__autocreate"));
        let second = items.get(1).and_then(Value::as_array).unwrap();
        assert_eq!(second.get("target_id"), Some(&Value::Int(1)));
        // A single-value element keeps the last item: the autocreate array.
        let (v, errors) = validated("Python", false, true);
        assert!(errors.is_empty());
        let Some(Value::Array(last)) = v else {
            panic!("autocreate value");
        };
        assert!(last.contains_key("entity"));
    }

    #[test]
    fn year_range_and_formats() {
        assert_eq!(range_years("1902:2037", None, 0, "UTC"), (1902, 2037));
        // Stretched to the value's year; relative to the current year.
        assert_eq!(
            range_years("1902:2037", Some(-2_208_988_800), 0, "UTC"),
            (1900, 2037)
        );
        assert_eq!(
            range_years("-3:+3", None, 1_767_225_600, "UTC"),
            (2023, 2029)
        );
        assert_eq!(
            range_years("+3:-3", None, 1_767_225_600, "UTC"),
            (2023, 2029)
        );
        assert_eq!(format_ts(1_767_225_600, "UTC", HTML_DATE), "2026-01-01");
        assert_eq!(
            parse_ts("Y-m-d H:i:s", "2026-01-01 00:00:00", "UTC"),
            Some(1_767_225_600)
        );
    }

    #[test]
    fn states_json_like_php() {
        let mut checked = PhpArray::new();
        checked.insert("checked", Value::Bool(true));
        let mut sel = PhpArray::new();
        sel.insert(":input[name=\"revision\"]", Value::Array(checked));
        let mut v = PhpArray::new();
        v.insert("visible", Value::Array(sel));
        assert_eq!(
            json_encode(&Value::Array(v)),
            "{\"visible\":{\":input[name=\\u0022revision\\u0022]\":{\"checked\":true}}}"
        );
    }

    #[test]
    fn datetime_value_from_default() {
        let mut c = FormCallbacks::default();
        register(&mut c);
        let _ = crate::state::FormState::new();
    }
}
