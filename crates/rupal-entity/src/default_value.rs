//! The default values of configurable fields: `FieldConfigBase::getDefaultValue()` with the
//! `processDefaultValue()` of the item list classes that have one
//! (`DateTimeFieldItemList`, `DateRangeFieldItemList`). `create()` applies
//! them to a new entity (`ContentEntityBase::applyDefaultValue()`).

use rupal_component::datetime::{DateTimePlus, Settings, strtotime};
use rupal_php_compat::{PhpArray, Value};

/// `DateTimeItemInterface::DATETIME_STORAGE_FORMAT`.
const DATETIME_STORAGE_FORMAT: &str = "Y-m-d\\TH:i:s";
/// `DateTimeItemInterface::DATE_STORAGE_FORMAT`.
const DATE_STORAGE_FORMAT: &str = "Y-m-d";

fn text(a: &PhpArray, key: &str) -> String {
    a.get(key)
        .and_then(rupal_typed_data::php::to_string)
        .unwrap_or_default()
}

fn first(default: &PhpArray) -> PhpArray {
    match default.iter().next() {
        Some((_, Value::Array(a))) => a.clone(),
        _ => PhpArray::new(),
    }
}

/// `new DrupalDateTime($time, $timezone)` formatted with `format`, `now`
/// being the current time; `None` for a value PHP cannot parse.
fn date(time: &str, timezone: &str, format: &str, now: i64) -> Option<String> {
    let ts = strtotime(time, now)?;
    DateTimePlus::create_from_timestamp(ts, Some(timezone), &Settings::default())
        .ok()?
        .format(format)
}

/// `processDefaultValue($default_value, $entity, $definition)` of a field
/// of type `field_type` with the storage settings `settings`; `now` is the
/// current time and `timezone` `date_default_timezone_get()` (the user's
/// time zone of the request).
#[must_use]
pub fn process_default_value(
    field_type: &str,
    settings: &PhpArray,
    default: &PhpArray,
    now: i64,
    timezone: &str,
) -> PhpArray {
    let date_only = text(settings, "datetime_type") == "date";
    let item = first(default);
    let mut out = PhpArray::new();
    match field_type {
        // DateTimeFieldItemList::processDefaultValue().
        "datetime" if item.contains_key("default_date_type") => {
            let (tz, format) = if date_only {
                (timezone, DATE_STORAGE_FORMAT)
            } else {
                ("UTC", DATETIME_STORAGE_FORMAT)
            };
            let mut one = PhpArray::new();
            if let Some(v) = date(&text(&item, "default_date"), tz, format, now) {
                one.insert("value", Value::str(&v));
            }
            out.push(Value::Array(one));
            out
        }
        // DateRangeFieldItemList::processDefaultValue(): start and end in
        // UTC (all-day ranges are stored like date and time ranges).
        "daterange"
            if !text(&item, "default_date_type").is_empty()
                || !text(&item, "default_end_date_type").is_empty() =>
        {
            let format = if date_only {
                DATE_STORAGE_FORMAT
            } else {
                DATETIME_STORAGE_FORMAT
            };
            let mut one = PhpArray::new();
            if !text(&item, "default_date_type").is_empty()
                && let Some(v) = date(&text(&item, "default_date"), "UTC", format, now)
            {
                one.insert("value", Value::str(&v));
            }
            if !text(&item, "default_end_date_type").is_empty()
                && let Some(v) = date(&text(&item, "default_end_date"), "UTC", format, now)
            {
                one.insert("end_value", Value::str(&v));
            }
            out.push(Value::Array(one));
            out
        }
        _ => default.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arr(pairs: &[(&str, &str)]) -> PhpArray {
        let mut a = PhpArray::new();
        for (k, v) in pairs {
            a.insert(*k, Value::str(v));
        }
        a
    }

    fn list(item: PhpArray) -> PhpArray {
        let mut l = PhpArray::new();
        l.push(Value::Array(item));
        l
    }

    #[test]
    fn datetime_defaults() {
        // 2026-12-07 23:30:00 UTC = 2026-12-08 00:30 in Europe/Berlin.
        let now = 1_796_686_200;
        let dt = arr(&[("datetime_type", "datetime")]);
        let d = arr(&[("datetime_type", "date")]);
        let now_default = list(arr(&[
            ("default_date_type", "now"),
            ("default_date", "now"),
        ]));
        let got = process_default_value("datetime", &dt, &now_default, now, "Europe/Berlin");
        assert_eq!(got, list(arr(&[("value", "2026-12-07T23:30:00")])));
        let got = process_default_value("datetime", &d, &now_default, now, "Europe/Berlin");
        assert_eq!(got, list(arr(&[("value", "2026-12-08")])));
        let rel = list(arr(&[
            ("default_date_type", "relative"),
            ("default_date", "+1 day"),
        ]));
        let got = process_default_value("datetime", &dt, &rel, now, "UTC");
        assert_eq!(got, list(arr(&[("value", "2026-12-08T23:30:00")])));
        let range = list(arr(&[
            ("default_date_type", "now"),
            ("default_date", "now"),
            ("default_end_date_type", "relative"),
            ("default_end_date", "+1 day"),
        ]));
        let got = process_default_value("daterange", &dt, &range, now, "Europe/Berlin");
        assert_eq!(
            got,
            list(arr(&[
                ("value", "2026-12-07T23:30:00"),
                ("end_value", "2026-12-08T23:30:00")
            ]))
        );
        let plain = list(arr(&[("value", "x")]));
        assert_eq!(
            process_default_value("string", &dt, &plain, now, "UTC"),
            plain
        );
    }
}
