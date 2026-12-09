//! PHP's `strtotime($value, $base)` for the values Drupal passes to it:
//! the `date` views filter and the
//! relative default values of `datetime`/`daterange` fields
//! (`DateTimeFieldItemList`).

use super::{DateTimePlus, Settings};

/// Days since 1970-01-01 of a proleptic Gregorian date.
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The date of a day count (inverse of [`days_from_civil`]).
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

/// `strtotime($value, $base)` in UTC for the values the `date` filter
/// takes: absolute dates (`2026-03-01`, `2026-02-01 12:00:00`, ISO forms
/// that `DateTimePlus` parses), `now`, `today`/`midnight`, and relative
/// phrases (`-30 days`, `+1 month -3 days`, `-2 weeks`, `1 year`). PHP's
/// `intval(FALSE)` of an unparsable value is 0: `None` here, the caller
/// uses 0.
#[must_use]
pub fn strtotime(value: &str, base: i64) -> Option<i64> {
    let v = value.trim().to_ascii_lowercase();
    if v.is_empty() {
        return None;
    }
    if let Some(t) = relative(&v, base) {
        return Some(t);
    }
    let d = DateTimePlus::new(value.trim(), Some("UTC"), &Settings::default()).ok()?;
    if d.has_errors() {
        return None;
    }
    d.timestamp()
}

/// The relative formats: a sequence of `[+-]N unit`, `now`, `today`,
/// `midnight`, `tomorrow`, `yesterday`.
fn relative(v: &str, base: i64) -> Option<i64> {
    let words: Vec<&str> = v.split_whitespace().collect();
    let mut t = base;
    let mut i = 0;
    let mut any = false;
    while i < words.len() {
        let w = words[i];
        match w {
            "now" => {
                i += 1;
                any = true;
                continue;
            }
            "today" | "midnight" => {
                t = t.div_euclid(86_400) * 86_400;
                i += 1;
                any = true;
                continue;
            }
            "tomorrow" => {
                t = t.div_euclid(86_400) * 86_400 + 86_400;
                i += 1;
                any = true;
                continue;
            }
            "yesterday" => {
                t = t.div_euclid(86_400) * 86_400 - 86_400;
                i += 1;
                any = true;
                continue;
            }
            _ => {}
        }
        // `+1`, `-30`, `1`, or `+1day` written together.
        let (number, unit) = match split_number(w) {
            Some((n, rest)) if !rest.is_empty() => (n, rest.to_owned()),
            Some((n, _)) => {
                let unit = words.get(i + 1)?;
                i += 1;
                (n, (*unit).to_owned())
            }
            None => return None,
        };
        i += 1;
        t = add_unit(t, number, unit.trim_end_matches('s'))?;
        any = true;
    }
    any.then_some(t)
}

fn split_number(w: &str) -> Option<(i64, &str)> {
    let digits_start = usize::from(w.starts_with(['+', '-']));
    let end = w[digits_start..]
        .find(|c: char| !c.is_ascii_digit())
        .map_or(w.len(), |e| digits_start + e);
    if end == digits_start {
        return None;
    }
    let n: i64 = w[digits_start..end].parse().ok()?;
    let n = if w.starts_with('-') { -n } else { n };
    Some((n, &w[end..]))
}

fn add_unit(t: i64, n: i64, unit: &str) -> Option<i64> {
    let seconds = match unit {
        "sec" | "second" => 1,
        "min" | "minute" => 60,
        "hour" => 3600,
        "day" => 86_400,
        "week" => 604_800,
        "fortnight" | "forthnight" => 1_209_600,
        "month" | "year" => {
            let months = if unit == "year" { n * 12 } else { n };
            let days = t.div_euclid(86_400);
            let rest = t.rem_euclid(86_400);
            let (y, m, d) = civil_from_days(days);
            let total = y * 12 + (m - 1) + months;
            let (ny, nm) = (total.div_euclid(12), total.rem_euclid(12) + 1);
            // timelib normalizes an overflowing day into the next month.
            return Some((days_from_civil(ny, nm, 1) + d - 1) * 86_400 + rest);
        }
        _ => return None,
    };
    Some(t + n * seconds)
}

#[cfg(test)]
mod tests {
    use super::strtotime;

    #[test]
    fn invalid_values() {
        assert_eq!(strtotime("not a date", 0), None);
        assert_eq!(strtotime("+1 day", 0), Some(86_400));
    }
}
