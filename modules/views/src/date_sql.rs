//! Date helpers of the views handlers:
//! `MysqlDateSql` (`getDateField()`, `getDateFormat()`,
//! `setFieldTimezoneOffset()`), PHP's `strtotime($value, 0)` for the
//! values of the `date` filter and `date($format, $timestamp)` for the
//! date default arguments.

use rupal_component::datetime::{DateTimePlus, Settings};

/// `MysqlDateSql::$replace`: PHP `date()` characters to MySQL
/// `DATE_FORMAT()` characters.
const MYSQL_REPLACE: &[(char, &str)] = &[
    ('Y', "%Y"),
    ('y', "%y"),
    ('o', "%x"),
    ('M', "%b"),
    ('m', "%m"),
    ('n', "%c"),
    ('F', "%M"),
    ('D', "%a"),
    ('d', "%d"),
    ('l', "%W"),
    ('j', "%e"),
    ('W', "%v"),
    ('H', "%H"),
    ('h', "%h"),
    ('i', "%i"),
    ('s', "%s"),
    ('A', "%p"),
];

/// `Sql::getDateField("$alias.$field")`: the timestamp column as a MySQL
/// date (`DATE_ADD('19700101', INTERVAL <field> SECOND)`), shifted by the
/// time zone offset of the request (`getTimezoneOffset()`) when it is not
/// zero.
#[must_use]
pub fn mysql_date_field(field: &str, timezone_offset: i64) -> String {
    let date = format!("DATE_ADD('19700101', INTERVAL {field} SECOND)");
    if timezone_offset == 0 {
        date
    } else {
        format!("({date} + INTERVAL {timezone_offset} SECOND)")
    }
}

/// `Sql::getDateFormat($field, $format)`: `DATE_FORMAT($field, '<format>')`
/// with `strtr()` of [`MYSQL_REPLACE`].
#[must_use]
pub fn mysql_date_format(field: &str, format: &str) -> String {
    let mut out = String::new();
    for c in format.chars() {
        match MYSQL_REPLACE.iter().find(|(k, _)| *k == c) {
            Some((_, r)) => out.push_str(r),
            None => out.push(c),
        }
    }
    format!("DATE_FORMAT({field}, '{out}')")
}

/// `date($format, $timestamp)` in UTC (`date_default_timezone_get()` of a
/// site whose request zone is UTC; the caller passes the zone).
#[must_use]
pub fn php_date(format: &str, timestamp: i64, timezone: &str) -> String {
    DateTimePlus::create_from_timestamp(timestamp, Some(timezone), &Settings::default())
        .ok()
        .and_then(|d| d.format(format))
        .unwrap_or_default()
}

/// `strtotime($value, $base)` (moved to rupal-component, shared with the
/// datetime default values.
pub use rupal_component::datetime::strtotime;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strtotime_like_php() {
        // php -r 'var_dump(strtotime("-30 days", 0));' and the others.
        assert_eq!(strtotime("-30 days", 0), Some(-2_592_000));
        assert_eq!(strtotime("-2 weeks", 0), Some(-1_209_600));
        assert_eq!(strtotime("-1 year", 0), Some(-31_536_000));
        assert_eq!(strtotime("+1 day", 0), Some(86_400));
        assert_eq!(strtotime("+1 month -3 days", 0), Some(2_419_200));
        assert_eq!(strtotime("2026-03-01", 0), Some(1_772_323_200));
        assert_eq!(strtotime("2026-02-01 12:00:00", 0), Some(1_769_947_200));
        assert_eq!(strtotime("", 0), None);
    }

    #[test]
    fn mysql_formulas() {
        assert_eq!(
            mysql_date_format(&mysql_date_field("node_field_data.created", 0), "Ymd"),
            "DATE_FORMAT(DATE_ADD('19700101', INTERVAL node_field_data.created SECOND), '%Y%m%d')"
        );
        assert_eq!(
            mysql_date_field("t.c", 3600),
            "(DATE_ADD('19700101', INTERVAL t.c SECOND) + INTERVAL 3600 SECOND)"
        );
        assert_eq!(php_date("Ym", 1_769_904_000, "UTC"), "202602");
    }
}
