//! The `datelist` form element (`Drupal\Core\Datetime\Element\Datelist`):
//! one select (or textfield, `#date_text_parts`) per date part of
//! `#date_part_order`, the options of `DateHelper`. Used by the
//! `datetime_datelist` and `daterange_datelist` widgets.
//!
//! As for the `datetime` element, the `object` part of the value is the
//! Unix timestamp (PHP: a `DrupalDateTime`), and a `#default_value` is
//! `['__drupal_datetime' => <timestamp>]`.

use rupal_component::datetime::{DateTimePlus, Settings};
use rupal_php_compat::{PhpArray, Value};

use crate::builder::{FormCallbacks, Input};
use crate::entity_elements::{
    element_title, format_ts, now_ts, object_ts, parse_ts, range_years, rupal_typed_data_int,
    timezone_of,
};
use crate::php::{self, get, set, to_str};

const DATELIST: &str = "Drupal\\Core\\Datetime\\Element\\Datelist";

fn arr(pairs: &[(&str, Value)]) -> PhpArray {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    a
}

fn callbacks(method: &str) -> Value {
    let mut cb = PhpArray::new();
    cb.push(Value::str(DATELIST));
    cb.push(Value::str(method));
    let mut a = PhpArray::new();
    a.push(Value::Array(cb));
    Value::Array(a)
}

/// `Datelist::getInfo()` with the `#value_callback`.
#[must_use]
pub fn element_info() -> PhpArray {
    let mut wrappers = PhpArray::new();
    wrappers.push(Value::str("datetime_wrapper"));
    let mut order = PhpArray::new();
    for p in ["year", "month", "day", "hour", "minute"] {
        order.push(Value::str(p));
    }
    let mut value_callback = PhpArray::new();
    value_callback.push(Value::str(DATELIST));
    value_callback.push(Value::str("valueCallback"));
    arr(&[
        ("#input", Value::Bool(true)),
        ("#element_validate", callbacks("validateDatelist")),
        ("#process", callbacks("processDatelist")),
        ("#theme", Value::str("datetime_form")),
        ("#theme_wrappers", Value::Array(wrappers)),
        ("#date_part_order", Value::Array(order)),
        ("#date_year_range", Value::str("1900:2050")),
        ("#date_increment", Value::Int(1)),
        ("#date_date_callbacks", Value::Array(PhpArray::new())),
        ("#value_callback", Value::Array(value_callback)),
    ])
}

/// `#date_part_order` as strings.
fn part_order(el: &PhpArray, default: &[&str]) -> Vec<String> {
    match get(el, "#date_part_order") {
        Some(Value::Array(a)) if !a.is_empty() => a.iter().map(|(_, v)| to_str(v)).collect(),
        _ => default.iter().map(|s| (*s).to_owned()).collect(),
    }
}

/// `intval($element['#date_increment'])`.
fn increment_of(el: &PhpArray) -> i64 {
    get(el, "#date_increment").map_or(1, rupal_typed_data_int)
}

/// `checkEmptyInputs($input, $parts)`: the parts without a non-empty
/// string value.
fn check_empty_inputs(input: &PhpArray, parts: &[String]) -> Vec<String> {
    parts
        .iter()
        .filter(|p| match input.get(p.as_str()) {
            None | Some(Value::Null) => true,
            Some(v) => to_str(v).is_empty(),
        })
        .cloned()
        .collect()
}

/// The PHP date format of a part.
fn part_format(part: &str, ampm: bool) -> &'static str {
    match part {
        "day" => "j",
        "month" => "n",
        "year" => "Y",
        "hour" if ampm => "g",
        "hour" => "G",
        "minute" => "i",
        "second" => "s",
        "ampm" => "a",
        _ => "",
    }
}

/// Days from 1970-01-01 of a proleptic Gregorian date (month and day may
/// overflow like PHP's `setDate()`).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let (year, month) = (
        year + (month - 1).div_euclid(12),
        (month - 1).rem_euclid(12) + 1,
    );
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The date `(year, month, day)` of a day number of [`days_from_civil`].
fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// A wall clock time in `tz` as a timestamp; the date may overflow
/// (`setDate()`), the hour may be 24 (`setTime(24, ...)`: the next day).
fn wall_ts(
    (year, month, day): (i64, i64, i64),
    (hour, minute, second): (i64, i64, i64),
    tz: &str,
) -> Option<i64> {
    let days = days_from_civil(year, month, day) + hour.div_euclid(24);
    let hour = hour.rem_euclid(24);
    let (y, m, d) = civil_from_days(days);
    parse_ts(
        "Y-m-d H:i:s",
        &format!("{y:04}-{m:02}-{d:02} {hour:02}:{minute:02}:{second:02}"),
        tz,
    )
}

/// `Datelist::incrementRound($date, $increment)`: minutes and seconds
/// rounded to the increment (a rounded 24:00 moves to the next day, and
/// PHP then sets the day once more: kept).
fn increment_round(ts: i64, increment: i64, tz: &str) -> i64 {
    if increment <= 1 {
        return ts;
    }
    let f = |format: &str| -> i64 { format_ts(ts, tz, format).parse().unwrap_or(0) };
    let (year, month, mut day) = (f("Y"), f("n"), f("j"));
    let mut hour = f("H");
    let round = |v: i64| -> i64 {
        // PHP round() of a positive float: half away from zero.
        #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
        let r = ((v as f64) / (increment as f64)).round() as i64;
        r * increment
    };
    let mut second = round(f("s"));
    let mut minute = f("i");
    if second == 60 {
        minute += 1;
        second = 0;
    }
    minute = round(minute);
    if minute == 60 {
        hour += 1;
        minute = 0;
    }
    // setTime($hour, $minute, $second).
    let Some(mut out) = wall_ts((year, month, day), (hour, minute, second), tz) else {
        return ts;
    };
    if hour == 24 {
        // setDate($year, $month, $day + 1) with the year and month of the
        // date after setTime().
        day += 1;
        let year: i64 = format_ts(out, tz, "Y").parse().unwrap_or(year);
        let month: i64 = format_ts(out, tz, "n").parse().unwrap_or(month);
        if let Some(t) = wall_ts((year, month, day), (0, minute, second), tz) {
            out = t;
        }
    }
    out
}

/// `DateHelper` option lists (`$required`: without the `'' => ''` option).
fn options(pairs: Vec<(Value, Value)>, required: bool) -> PhpArray {
    let mut out = PhpArray::new();
    if !required {
        out.insert("", Value::str(""));
    }
    for (k, v) in pairs {
        out.insert(php::value_key(&k), v);
    }
    out
}

fn tc(text: &str, context: &str) -> Value {
    Value::str(&rupal_string_translation::translate(text, context))
}

/// Registers the callbacks.
pub fn register(c: &mut FormCallbacks) {
    c.value(&format!("{DATELIST}::valueCallback"), |el, input, state| {
        if !el.contains_key("#date_timezone") {
            // date_default_timezone_get(): the widgets always set it.
            el.insert("#date_timezone", Value::str("UTC"));
        }
        let tz = timezone_of(el);
        let parts = part_order(el, &["year", "month", "day", "hour", "minute"]);
        let increment = increment_of(el);
        let mut date: Option<i64> = None;
        let mut out = match input {
            Input::Value(v) => {
                let input = match v {
                    Value::Array(a) => a.clone(),
                    _ => PhpArray::new(),
                };
                if check_empty_inputs(&input, &parts).is_empty() {
                    let mut input = input.clone();
                    if let Some(ampm) = input.get("ampm").map(to_str) {
                        let hour = input.get("hour").map_or(0, rupal_typed_data_int);
                        if ampm == "pm" && hour < 12 {
                            input.insert("hour", Value::Int(hour + 12));
                        } else if ampm == "am" && hour == 12 {
                            input.insert("hour", Value::Int(hour - 12));
                        }
                        input.remove("ampm");
                    }
                    match DateTimePlus::create_from_array(&input, Some(&tz), &Settings::default()) {
                        Ok(d) if !d.has_errors() => {
                            date = d.timestamp().map(|ts| increment_round(ts, increment, &tz));
                        }
                        Ok(_) => {}
                        Err(_) => {
                            let _ = state.set_error(
                                el,
                                crate::php::t(
                                    "Selected combination of day and month is not valid.",
                                    &[],
                                ),
                            );
                        }
                    }
                }
                input
            }
            Input::None => {
                let mut out = PhpArray::new();
                for p in &parts {
                    out.insert(p.as_str(), Value::str(""));
                }
                if let Some(Value::Array(d)) = get(el, "#default_value")
                    && let Some(ts) = d.get("__drupal_datetime")
                {
                    let ts = increment_round(rupal_typed_data_int(ts), increment, &tz);
                    let ampm = parts.iter().any(|p| p == "ampm");
                    for p in &parts {
                        out.insert(
                            p.as_str(),
                            Value::str(&format_ts(ts, &tz, part_format(p, ampm))),
                        );
                    }
                    date = Some(ts);
                }
                out
            }
        };
        out.insert("object", date.map_or(Value::Null, Value::Int));
        Some(Value::Array(out))
    });
    c.process(&format!("{DATELIST}::processDatelist"), |mut el, _, _| {
        let value = get(&el, "#value").cloned().unwrap_or(Value::Null);
        let date = object_ts(&value);
        let tz = timezone_of(&el);
        set(&mut el, "#tree", Value::Bool(true));
        let order = part_order(&el, &["year", "month", "day"]);
        let all_parts = part_order(&el, &["year", "month", "day", "hour", "minute"]);
        let ampm = all_parts.iter().any(|p| p == "ampm");
        let text_parts: Vec<String> = php::arr(&el, "#date_text_parts")
            .iter()
            .map(|(_, v)| to_str(v))
            .collect();
        let required = crate::php::truthy(&el, "#required");
        let increment = increment_of(&el).max(1);
        let numbers = |range: std::ops::RangeInclusive<i64>, step: i64, pad: bool| {
            range
                .step_by(usize::try_from(step).unwrap_or(1))
                .map(|i| {
                    let label = if pad {
                        Value::str(&format!("{i:02}"))
                    } else {
                        Value::Int(i)
                    };
                    (Value::Int(i), label)
                })
                .collect::<Vec<_>>()
        };
        for part in &order {
            let format = part_format(part, ampm);
            let (opts, title) = match part.as_str() {
                "day" => (numbers(1..=31, 1, false), crate::php::t("Day", &[])),
                "month" => (
                    [
                        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct",
                        "Nov", "Dec",
                    ]
                    .iter()
                    .zip(1..)
                    .map(|(m, i)| (Value::Int(i), tc(m, "Abbreviated month name")))
                    .collect(),
                    crate::php::t("Month", &[]),
                ),
                "year" => {
                    let range = get(&el, "#date_year_range")
                        .map(to_str)
                        .unwrap_or_else(|| "1900:2050".into());
                    let (mut min, mut max) = range_years(&range, date, now_ts(), &tz);
                    // DateHelper::years(): empty bounds are 3 years around
                    // the request time.
                    let this_year: i64 = format_ts(now_ts(), "UTC", "Y").parse().unwrap_or(1970);
                    if min == 0 {
                        min = this_year - 3;
                    }
                    if max == 0 {
                        max = this_year + 3;
                    }
                    (numbers(min..=max, 1, false), crate::php::t("Year", &[]))
                }
                "hour" => (
                    if ampm {
                        numbers(1..=12, 1, false)
                    } else {
                        numbers(0..=23, 1, false)
                    },
                    crate::php::t("Hour", &[]),
                ),
                "minute" => (
                    numbers(0..=59, increment, true),
                    crate::php::t("Minute", &[]),
                ),
                "second" => (
                    numbers(0..=59, increment, true),
                    tc("Second", "PHP date format"),
                ),
                "ampm" => (
                    vec![
                        (Value::str("am"), tc("am", "ampm")),
                        (Value::str("pm"), tc("pm", "ampm")),
                    ],
                    crate::php::t("AM/PM", &[]),
                ),
                _ => (Vec::new(), Value::str("")),
            };
            let default = match &value {
                Value::Array(a) => a
                    .get(part.as_str())
                    .map(to_str)
                    .filter(|v| !v.trim().is_empty())
                    .unwrap_or_default(),
                _ => String::new(),
            };
            let text = date.map_or(default, |ts| format_ts(ts, &tz, format));
            // `if (!empty($value) && $part != 'ampm') $value = intval($value)`.
            let part_value = if !crate::entity_elements::php_empty_str(&text) && part != "ampm" {
                Value::Int(text.trim().parse::<i64>().unwrap_or_else(|_| {
                    text.chars()
                        .take_while(char::is_ascii_digit)
                        .collect::<String>()
                        .parse()
                        .unwrap_or(0)
                }))
            } else {
                Value::str(&text)
            };
            php::arr_mut(&mut el, "#attributes").insert("title", title.clone());
            let attributes = php::arr(&el, "#attributes");
            let kind = if text_parts.iter().any(|p| p == part) {
                "textfield"
            } else {
                "select"
            };
            set(
                &mut el,
                part,
                Value::Array(arr(&[
                    ("#type", Value::str(kind)),
                    ("#title", title.clone()),
                    ("#value", part_value),
                    ("#attributes", Value::Array(attributes)),
                    ("#options", Value::Array(options(opts, required))),
                    ("#required", Value::Bool(required)),
                    ("#error_no_message", Value::Bool(false)),
                    ("#empty_option", title),
                ])),
            );
        }
        // `#date_date_callbacks`: none in core; a callback is not ported.
        if !php::arr(&el, "#date_date_callbacks").is_empty() {
            return Err(crate::FormError::NotImplemented(
                "datelist #date_date_callbacks".into(),
            ));
        }
        Ok(el)
    });
    c.element_validate(&format!("{DATELIST}::validateDatelist"), |el, state, _| {
        let parents = php::parents(el);
        let title = element_title(el, state);
        // NestedArray::getValue($form_state->getValues(), $parents, $exists).
        let Some(input) = state.get_value_at(&parents).cloned() else {
            return Ok(());
        };
        let input = match input {
            Value::Array(a) => a,
            _ => PhpArray::new(),
        };
        let parts = part_order(el, &["year", "month", "day", "hour", "minute"]);
        let all_empty = check_empty_inputs(&input, &parts);
        let empty = |k: &str| {
            input
                .get(k)
                .is_none_or(|v| crate::entity_elements::php_empty_str(&to_str(v)))
        };
        let required = crate::php::truthy(el, "#required");
        if empty("year") && empty("month") && empty("day") {
            if required {
                state.set_error(
                    el,
                    crate::php::t("The %field date is required.", &[("%field", title)]),
                )?;
            } else {
                state.set_value_for_element(el, Value::Null);
            }
        } else if !all_empty.is_empty() {
            for part in &all_empty {
                state.set_error(
                    el,
                    crate::php::t(
                        "The %field date is incomplete.",
                        &[("%field", title.clone())],
                    ),
                )?;
                if let Some(Value::Array(child)) = get(el, part) {
                    let child = child.clone();
                    state.set_error(
                        &child,
                        crate::php::t(
                            "A value must be selected for %part.",
                            &[("%part", Value::str(part))],
                        ),
                    )?;
                }
            }
        } else if let Some(ts) = input.get("object").and_then(|v| match v {
            Value::Int(i) => Some(*i),
            _ => None,
        }) {
            let mut v = input.clone();
            v.insert("object", Value::Int(ts));
            state.set_value_for_element(el, Value::Array(v));
        } else if state.get_error(el).is_none() {
            state.set_error(
                el,
                crate::php::t("The %field date is invalid.", &[("%field", title)]),
            )?;
        }
        Ok(())
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn civil_days_round_trip_and_overflow() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(civil_from_days(days_from_civil(2026, 2, 32)), (2026, 3, 4));
        assert_eq!(civil_from_days(days_from_civil(2026, 13, 1)), (2027, 1, 1));
    }

    #[test]
    fn increment_round_like_php() {
        // 2026-01-15 10:07:00 UTC, increment 15 → 10:00; 10:08 → 10:15.
        let t = parse_ts("Y-m-d H:i:s", "2026-01-15 10:07:00", "UTC").unwrap_or(0);
        assert_eq!(
            format_ts(increment_round(t, 15, "UTC"), "UTC", "H:i"),
            "10:00"
        );
        let t = parse_ts("Y-m-d H:i:s", "2026-01-15 10:08:00", "UTC").unwrap_or(0);
        assert_eq!(
            format_ts(increment_round(t, 15, "UTC"), "UTC", "H:i"),
            "10:15"
        );
        // 23:53 → 24:00: setTime() rolls to Feb 1, then setDate(2026, 2, 32).
        let t = parse_ts("Y-m-d H:i:s", "2026-01-31 23:53:00", "UTC").unwrap_or(0);
        assert_eq!(
            format_ts(increment_round(t, 15, "UTC"), "UTC", "Y-m-d H:i"),
            "2026-03-04 00:00"
        );
    }

    #[test]
    fn empty_inputs() {
        let mut input = PhpArray::new();
        input.insert("year", Value::str("2026"));
        input.insert("month", Value::str(""));
        let parts: Vec<String> = ["year", "month", "day"].map(String::from).to_vec();
        assert_eq!(check_empty_inputs(&input, &parts), ["month", "day"]);
    }
}
