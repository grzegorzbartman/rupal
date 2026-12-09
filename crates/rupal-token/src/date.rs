//! The parts of `DateFormatter` that the core tokens use: `format()`,
//! `formatDiff()`/`formatTimeDiffSince()` and the cacheability of
//! `DateFormat::load()`.

use crate::{TokenEnvironment, TokenValue};
use rupal_cache::{CacheableMetadata, MaxAge};
use rupal_component::datetime::{DateTimePlus, Settings};

/// The pattern of a date format config entity (`core.date_format.<id>`).
fn pattern(env: &dyn TokenEnvironment, id: &str) -> Option<String> {
    env.config_string(&format!("core.date_format.{id}"), &["pattern"])
}

/// `DateFormatter::format($timestamp, $type, $format, $timezone, $langcode)`.
/// Day and month names in the request's interface language.
pub fn format(
    env: &dyn TokenEnvironment,
    timestamp: i64,
    kind: &str,
    custom: &str,
    timezone: Option<&str>,
) -> String {
    let mut fmt = custom.to_owned();
    if !kind.is_empty()
        && kind != "custom"
        && let Some(p) = pattern(env, kind)
    {
        fmt = p;
    }
    if fmt.is_empty() {
        fmt = pattern(env, "fallback").unwrap_or_default();
    }
    let tz = timezone.map_or_else(|| env.timezone(), str::to_owned);
    DateTimePlus::create_from_timestamp(timestamp, Some(&tz), &Settings::default())
        .ok()
        .and_then(|d| rupal_string_translation::format_date(&d, &fmt, None))
        .unwrap_or_default()
}

/// `$bubbleable_metadata->addCacheableDependency(DateFormat::load($id))`:
/// a date format entity has the tag `rendered`; a missing one (NULL) makes
/// the result uncacheable.
pub fn add_date_format_dependency(
    env: &dyn TokenEnvironment,
    id: &str,
    metadata: &mut CacheableMetadata,
) {
    if env.config(&format!("core.date_format.{id}")).is_some() {
        metadata.add_tags(&["rendered".to_owned()]);
    } else {
        metadata.merge_max_age(MaxAge::UNCACHEABLE);
    }
}

fn plural(n: i64, one: &str, many: &str) -> String {
    if n == 1 {
        one.replace("@count", "1")
    } else {
        many.replace("@count", &n.to_string())
    }
}

/// `DateFormatter::formatDiff($from, $to, ['granularity' => $granularity])`
/// (strict). `0 seconds` is a `TranslatableMarkup`, the other results are
/// strings.
pub fn format_diff(env: &dyn TokenEnvironment, from: i64, to: i64, granularity: i64) -> TokenValue {
    match format_diff_in(&env.timezone(), from, to, granularity) {
        Some(s) => TokenValue::plain(s),
        None => TokenValue::markup("0 seconds"),
    }
}

/// `DateFormatter::formatDiff()` in the time zone `timezone`: `None` is the
/// `0 seconds` result.
#[must_use]
pub fn format_diff_in(timezone: &str, from: i64, to: i64, granularity: i64) -> Option<String> {
    let zero = || None;
    if from > to {
        return zero();
    }
    let tz = jiff::tz::TimeZone::get(timezone).unwrap_or(jiff::tz::TimeZone::UTC);
    let (Ok(a), Ok(b)) = (
        jiff::Timestamp::from_second(from),
        jiff::Timestamp::from_second(to),
    ) else {
        return zero();
    };
    let a = a.to_zoned_datetime(tz.clone()).datetime();
    let b = b.to_zoned_datetime(tz).datetime();
    let Ok(span) = a.until((jiff::Unit::Year, b)) else {
        return zero();
    };
    let parts = [
        ('y', i64::from(span.get_years())),
        ('m', i64::from(span.get_months())),
        ('d', i64::from(span.get_days())),
        ('h', i64::from(span.get_hours())),
        ('i', span.get_minutes()),
        ('s', span.get_seconds()),
    ];
    let mut granularity = granularity;
    let mut output = String::new();
    for (key, value) in parts {
        if value > 0 {
            let piece = match key {
                'y' => plural(value, "@count year", "@count years"),
                'm' => plural(value, "@count month", "@count months"),
                'd' => {
                    let mut piece = String::new();
                    let mut days = value;
                    let weeks = days / 7;
                    if weeks > 0 {
                        piece.push_str(&plural(weeks, "@count week", "@count weeks"));
                        days -= weeks * 7;
                        granularity -= 1;
                    }
                    if (output.is_empty() || weeks > 0) && granularity > 0 && days > 0 {
                        if !piece.is_empty() {
                            piece.push(' ');
                        }
                        piece.push_str(&plural(days, "@count day", "@count days"));
                    } else {
                        granularity = 0;
                    }
                    piece
                }
                'h' => plural(value, "@count hour", "@count hours"),
                'i' => plural(value, "@count minute", "@count minutes"),
                _ => plural(value, "@count second", "@count seconds"),
            };
            if !output.is_empty() && !piece.is_empty() {
                output.push(' ');
            }
            output.push_str(&piece);
            granularity -= 1;
        } else if !output.is_empty() {
            break;
        }
        if granularity <= 0 {
            break;
        }
    }
    if output.is_empty() {
        return zero();
    }
    Some(output)
}

/// `DateFormatter::formatInterval($interval, $granularity)` (English):
/// `"1 day 2 hours"`, `"0 sec"` for 0.
#[must_use]
pub fn format_interval(interval: i64, granularity: i64) -> String {
    const UNITS: [(&str, &str, i64); 7] = [
        ("@count year", "@count years", 31_536_000),
        ("@count month", "@count months", 2_592_000),
        ("@count week", "@count weeks", 604_800),
        ("@count day", "@count days", 86_400),
        ("@count hour", "@count hours", 3_600),
        ("@count min", "@count min", 60),
        ("@count sec", "@count sec", 1),
    ];
    let mut interval = interval;
    let mut granularity = granularity;
    let mut output = String::new();
    for (one, many, value) in UNITS {
        if interval >= value {
            if !output.is_empty() {
                output.push(' ');
            }
            output.push_str(&plural(interval / value, one, many));
            interval %= value;
            granularity -= 1;
        } else if !output.is_empty() {
            break;
        }
        if granularity == 0 {
            break;
        }
    }
    if output.is_empty() {
        "0 sec".into()
    } else {
        output
    }
}

/// `DateFormatter::formatTimeDiffSince($timestamp)`.
pub fn format_time_diff_since(env: &dyn TokenEnvironment, timestamp: i64) -> TokenValue {
    format_diff(env, timestamp, env.server_request_time(), 2)
}

#[cfg(test)]
mod interval_tests {
    use super::format_interval;

    #[test]
    fn intervals_like_php() {
        // The options of FileSystemForm::buildForm() (PHP 12.0.0-rc1).
        let got: Vec<String> = [21600, 43200, 86400, 604_800, 2_419_200, 7_776_000]
            .iter()
            .map(|i| format_interval(*i, 2))
            .collect();
        assert_eq!(
            got,
            [
                "6 hours", "12 hours", "1 day", "1 week", "4 weeks", "3 months"
            ]
        );
        assert_eq!(format_interval(0, 2), "0 sec");
        assert_eq!(format_interval(90061, 2), "1 day 1 hour");
    }
}
