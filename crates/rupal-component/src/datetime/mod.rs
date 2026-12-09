//! Port of `Drupal\Component\Datetime\DateTimePlus` and `Time`.
//!
//! PHP's `DateTime` engine (timelib) is not ported as a whole. What Drupal
//! uses is: dates from timestamps, from arrays (`createFromArray`), from ISO
//! strings (`Y-m-d`, `Y-m-d H:i(:s)`, `Y-m-d\TH:i(:s)`, `@timestamp`, `now`),
//! from a format (`createFromFormat`, the common format characters), and
//! `format()` with every `date()` character. Time zones come from jiff's
//! bundled copy of the IANA database (`jiff-tzdb`, never the host's
//! `/usr/share/zoneinfo`), with the zones' POSIX rules for future years, as
//! PHP's timelib; fixed-offset zones (`+01:00`, from `@ts`, `U`, `P`, `O`)
//! are supported like PHP's type-1 zones. Calendar arithmetic is in
//! `calendar` (PHP's year range is wider than jiff's -9999..=9999).

mod calendar;
mod format;
mod parse;
mod relative;
mod time;

use std::sync::LazyLock;

use jiff::tz::{AmbiguousOffset, TimeZone, TimeZoneDatabase};
use jiff::{Timestamp, civil};
use rupal_php_compat::{PhpArray, Value};

use calendar::{MICROS, Wall};
pub use relative::strtotime;
pub use time::{SystemTime, TimeInterface};

/// The bundled IANA database: the same results on every host.
static TZDB: LazyLock<TimeZoneDatabase> = LazyLock::new(TimeZoneDatabase::bundled);

/// An IANA zone by name, without regard to ASCII case (as PHP).
pub(crate) fn named_zone(name: &str) -> Option<TimeZone> {
    TZDB.get(name).ok()
}

/// A PHP `DateTimeZone`: an IANA zone or a fixed UTC offset (seconds).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Zone {
    /// An IANA zone from the bundled database (`TimeZone::UTC` for `UTC`).
    Named(TimeZone),
    Offset(i32),
}

/// An instant: microseconds since 1970-01-01 00:00:00 UTC.
type Micros = i64;

/// A jiff timestamp for a zone lookup. Instants outside jiff's range
/// (years -9999..=9999) use the offset at the edge of the range.
fn lookup_timestamp(utc: Micros) -> Timestamp {
    let t = utc.clamp(
        Timestamp::MIN.as_microsecond(),
        Timestamp::MAX.as_microsecond(),
    );
    Timestamp::from_microsecond(t).unwrap_or(Timestamp::UNIX_EPOCH)
}

/// A jiff civil time for a zone lookup, clamped to jiff's range.
fn lookup_civil(local: Wall) -> civil::DateTime {
    if local.year > 9999 {
        return civil::DateTime::MAX;
    }
    if local.year < -9999 {
        return civil::DateTime::MIN;
    }
    // The fields of a `Wall` are in range for jiff (year checked above).
    civil::DateTime::new(
        local.year as i16,
        local.month as i8,
        local.day as i8,
        local.hour as i8,
        local.minute as i8,
        local.second as i8,
        0,
    )
    .unwrap_or(civil::DateTime::MAX)
}

/// The wall time of `utc` at `offset` seconds east of UTC.
pub(crate) fn wall_time(utc: Micros, offset: i32) -> Option<Wall> {
    Some(Wall::from_micros(
        utc.checked_add(i64::from(offset) * MICROS)?,
    ))
}

/// The eras (UTC seconds, `[from, until)`) in which the IANA main data has
/// negative DST: winter time is "daylight saving time" with a save of -1h
/// (Ireland's legal "standard" time is summer time). PHP reads the system
/// tzdata, which is built from the main data (Debian tzdata 2026f in the
/// reference container). `jiff-tzdb` is built from the rearguard data,
/// which uses a positive save instead, so its DST flag is the opposite in
/// these eras. The offsets and abbreviations are the same.
/// This is the complete list of negative-DST zones of tzdata
/// (zones `Europe/Dublin`, `Africa/Windhoek`, `Africa/Casablanca`,
/// `Africa/El_Aaiun`, `Europe/Prague` and their links).
const NEGATIVE_DST_ERAS: [(&str, i64, i64); 7] = [
    // 1971-10-31 02:00 UTC: "1:00 Eire IST/GMT".
    ("Europe/Dublin", 57_722_400, i64::MAX),
    ("Eire", 57_722_400, i64::MAX),
    // 1994-03-21 00:00 CAT to 2017-10-24 00:00 CAT: "2:00 Namibia %s".
    ("Africa/Windhoek", 764_200_800, 1_508_796_000),
    // 2018-10-28 03:00 +01: "1:00 Morocco +01/+00" (Ramadan is DST).
    ("Africa/Casablanca", 1_540_692_000, i64::MAX),
    ("Africa/El_Aaiun", 1_540_692_000, i64::MAX),
    // 1946-12-01 03:00 CET to 1947-02-23 02:00 GMT: Czech winter time.
    ("Europe/Prague", -728_517_600, -721_260_000),
    ("Europe/Bratislava", -728_517_600, -721_260_000),
];

/// Whether `utc` is in a negative-DST era of the zone `name`.
fn in_negative_dst_era(name: &str, utc: Micros) -> bool {
    let secs = utc.div_euclid(MICROS);
    NEGATIVE_DST_ERAS
        .iter()
        .any(|(zone, from, until)| *zone == name && (*from..*until).contains(&secs))
}

/// The zone data of one instant.
#[derive(Debug, Clone)]
pub(crate) struct LocalInfo {
    pub(crate) name: String,
    pub(crate) abbr: String,
    pub(crate) offset: i32,
    pub(crate) dst: bool,
}

impl Zone {
    /// `new DateTimeZone($name)`: an IANA identifier (case-insensitive, as
    /// PHP) or an offset like `+01:00`.
    pub fn parse(name: &str) -> Option<Zone> {
        if let Some(offset) =
            parse::parse_offset(name.as_bytes()).filter(|(_, len)| *len == name.len())
        {
            return Some(Zone::Offset(offset.0));
        }
        named_zone(name).map(Zone::Named)
    }

    /// `DateTimeZone::getName()`.
    pub fn name(&self) -> String {
        match self {
            // Zones from the database always have a name.
            Zone::Named(tz) => tz.iana_name().unwrap_or("UTC").to_owned(),
            Zone::Offset(o) => offset_name(*o),
        }
    }

    pub(crate) fn info(&self, utc: Micros) -> LocalInfo {
        match self {
            Zone::Named(tz) => {
                let info = tz.to_offset_info(lookup_timestamp(utc));
                let name = self.name();
                let dst = info.dst().is_dst() != in_negative_dst_era(&name, utc);
                // tzdb "%z" zones store numeric abbreviations ("-03",
                // "+0545") in the TZif data, as PHP prints them.
                LocalInfo {
                    name,
                    abbr: info.abbreviation().to_owned(),
                    offset: info.offset().seconds(),
                    dst,
                }
            }
            Zone::Offset(o) => LocalInfo {
                name: offset_name(*o),
                abbr: format!("GMT{}", offset_name(*o).replace(':', "")),
                offset: *o,
                dst: false,
            },
        }
    }

    /// The UTC time of a wall time, as timelib resolves it: in a DST gap the
    /// offset before the gap is used (02:30 becomes 03:30), in an overlap
    /// the earlier instant (also the offset before the transition).
    pub(crate) fn utc_of(&self, local: Wall) -> Option<Micros> {
        let offset = match self {
            Zone::Offset(o) => *o,
            Zone::Named(tz) => match tz.to_ambiguous_timestamp(lookup_civil(local)).offset() {
                AmbiguousOffset::Unambiguous { offset } => offset.seconds(),
                AmbiguousOffset::Gap { before, .. } | AmbiguousOffset::Fold { before, .. } => {
                    before.seconds()
                }
            },
        };
        local.to_micros()?.checked_sub(i64::from(offset) * MICROS)
    }
}

fn offset_name(o: i32) -> String {
    let sign = if o < 0 { '-' } else { '+' };
    let a = o.unsigned_abs();
    format!("{sign}{:02}:{:02}", a / 3600, (a % 3600) / 60)
}

pub(crate) fn is_leap(y: i64) -> bool {
    y % 4 == 0 && (y % 100 != 0 || y % 400 == 0)
}

pub(crate) fn days_in_month(y: i64, m: u32) -> u32 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ if is_leap(y) => 29,
        _ => 28,
    }
}

/// Errors that PHP throws from `DateTimePlus` factories.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DateTimePlusError {
    /// `\InvalidArgumentException` (invalid array, format mismatch, ...).
    InvalidArgument(&'static str),
    /// `\UnexpectedValueException`: the created date does not match the input.
    UnexpectedValue,
    /// `DateTimeZone::__construct()`: unknown or bad time zone.
    UnknownTimezone(String),
}

impl std::fmt::Display for DateTimePlusError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidArgument(m) => f.write_str(m),
            Self::UnexpectedValue => {
                f.write_str("The created date does not match the input value.")
            }
            Self::UnknownTimezone(t) => write!(
                f,
                "DateTimeZone::__construct(): Unknown or bad timezone ({t})"
            ),
        }
    }
}

impl std::error::Error for DateTimePlusError {}

/// `DateTimePlus`: a date with a zone, or the errors that prevented it.
#[derive(Debug, Clone)]
pub struct DateTimePlus {
    /// The instant (UTC microseconds) and the zone; `None` on errors.
    datetime: Option<(Micros, Zone)>,
    errors: Vec<String>,
    langcode: Option<String>,
}

/// `DateTimePlus::FORMAT`.
pub const FORMAT: &str = "Y-m-d H:i:s";
/// `DateTimePlus::RFC7231`.
pub const RFC7231: &str = "D, d M Y H:i:s \\G\\M\\T";

/// The `$settings` of the factories.
#[derive(Debug, Clone, Default)]
pub struct Settings {
    pub langcode: Option<String>,
    /// `validate_format` of `createFromFormat()` (default true).
    pub validate_format: Option<bool>,
}

fn resolve_zone(timezone: Option<&str>) -> Result<Zone, DateTimePlusError> {
    match timezone.filter(|t| !t.is_empty() && *t != "0") {
        None => Ok(Zone::Named(TimeZone::UTC)),
        Some(t) => Zone::parse(t).ok_or_else(|| DateTimePlusError::UnknownTimezone(t.to_owned())),
    }
}

impl DateTimePlus {
    /// `new DateTimePlus($time, $timezone, $settings)` at the current time.
    ///
    /// `timezone` `None` is PHP's `date_default_timezone_get()`, which is
    /// UTC here: Drupal callers pass the user or site zone.
    pub fn new(
        time: &str,
        timezone: Option<&str>,
        settings: &Settings,
    ) -> Result<Self, DateTimePlusError> {
        Self::new_at(time, timezone, settings, Timestamp::now())
    }

    /// [`Self::new`] with a given current time for `now` and `''`.
    pub fn new_at(
        time: &str,
        timezone: Option<&str>,
        settings: &Settings,
        now: Timestamp,
    ) -> Result<Self, DateTimePlusError> {
        let zone = resolve_zone(timezone)?;
        let mut d = DateTimePlus {
            datetime: None,
            errors: Vec::new(),
            langcode: settings.langcode.clone(),
        };
        match parse::parse_time_string(time, zone, now.as_microsecond()) {
            Ok((utc, zone, warning)) => {
                if warning {
                    d.errors.push("The date is invalid.".to_owned());
                }
                d.datetime = Some((utc, zone));
            }
            Err(errors) => d.errors = errors,
        }
        Ok(d)
    }

    /// `DateTimePlus::createFromTimestamp($timestamp, $timezone)`.
    pub fn create_from_timestamp(
        timestamp: i64,
        timezone: Option<&str>,
        settings: &Settings,
    ) -> Result<Self, DateTimePlusError> {
        let zone = resolve_zone(timezone)?;
        let utc = timestamp
            .checked_mul(MICROS)
            .ok_or(DateTimePlusError::InvalidArgument(
                "The timestamp must be numeric.",
            ))?;
        Ok(DateTimePlus {
            datetime: Some((utc, zone)),
            errors: Vec::new(),
            langcode: settings.langcode.clone(),
        })
    }

    /// `DateTimePlus::createFromArray($date_parts, $timezone)`. Missing
    /// `year` is the current year; other missing parts are 1 or 0.
    pub fn create_from_array(
        date_parts: &PhpArray,
        timezone: Option<&str>,
        settings: &Settings,
    ) -> Result<Self, DateTimePlusError> {
        let now = Timestamp::now();
        let parts = prepare_array(date_parts, true, now);
        if !check_array(&parts) {
            return Err(DateTimePlusError::InvalidArgument(
                "The array contains invalid values.",
            ));
        }
        let iso = array_to_iso_prepared(&parts, true);
        Self::new_at(&iso, timezone, settings, now)
    }

    /// `DateTimePlus::createFromFormat($format, $time, $timezone, $settings)`.
    pub fn create_from_format(
        format: &str,
        time: &str,
        timezone: Option<&str>,
        settings: &Settings,
    ) -> Result<Self, DateTimePlusError> {
        Self::create_from_format_at(format, time, timezone, settings, Timestamp::now())
    }

    /// [`Self::create_from_format`] with a given current time.
    pub fn create_from_format_at(
        format: &str,
        time: &str,
        timezone: Option<&str>,
        settings: &Settings,
        now: Timestamp,
    ) -> Result<Self, DateTimePlusError> {
        let zone = resolve_zone(timezone)?;
        let (utc, zone) = parse::create_from_format(format, time, zone, now.as_microsecond())
            .ok_or(DateTimePlusError::InvalidArgument(
                "The date cannot be created from a format.",
            ))?;
        let d = DateTimePlus {
            datetime: Some((utc, zone)),
            errors: Vec::new(),
            langcode: settings.langcode.clone(),
        };
        if settings.validate_format.unwrap_or(true) {
            let formatted = d.format(format).unwrap_or_default();
            if !crate::php::loose_str_eq(formatted.as_bytes(), time.as_bytes()) {
                return Err(DateTimePlusError::UnexpectedValue);
            }
        }
        Ok(d)
    }

    /// `hasErrors()`.
    pub fn has_errors(&self) -> bool {
        !self.errors.is_empty()
    }

    /// `getErrors()`.
    pub fn errors(&self) -> &[String] {
        &self.errors
    }

    /// The langcode of `$settings['langcode']`.
    pub fn langcode(&self) -> Option<&str> {
        self.langcode.as_deref()
    }

    /// `getTimestamp()`.
    pub fn timestamp(&self) -> Option<i64> {
        self.datetime
            .as_ref()
            .map(|(utc, _)| utc.div_euclid(MICROS))
    }

    /// `getTimezone()`.
    pub fn timezone(&self) -> Option<Zone> {
        self.datetime.as_ref().map(|(_, z)| z.clone())
    }

    /// `setTimezone()`.
    pub fn set_timezone(&mut self, zone: Zone) {
        if let Some((_, z)) = &mut self.datetime {
            *z = zone;
        }
    }

    /// `setTimestamp()`.
    pub fn set_timestamp(&mut self, timestamp: i64) {
        if let (Some((utc, _)), Some(t)) = (&mut self.datetime, timestamp.checked_mul(MICROS)) {
            *utc = t;
        }
    }

    /// `setDefaultDateTime()`: 12:00:00 local time.
    pub fn set_default_date_time(&mut self) {
        if let Some((utc, zone)) = &mut self.datetime
            && let Some(local) = wall_time(*utc, zone.info(*utc).offset)
            && let Some(noon) = zone.utc_of(Wall {
                hour: 12,
                minute: 0,
                second: 0,
                micro: 0,
                ..local
            })
        {
            *utc = noon;
        }
    }

    /// `format($format)`: `None` when the date has errors (PHP `NULL`).
    pub fn format(&self, format: &str) -> Option<String> {
        self.format_in(format, None)
    }

    /// `format($format, ['timezone' => $tz])`.
    pub fn format_in(&self, fmt: &str, timezone: Option<Zone>) -> Option<String> {
        if self.has_errors() {
            return None;
        }
        let (utc, zone) = self.datetime.as_ref()?;
        let info = timezone.as_ref().unwrap_or(zone).info(*utc);
        let local = wall_time(*utc, info.offset)?;
        Some(format::format(&local, &info, utc.div_euclid(MICROS), fmt))
    }

    /// `render()` / `__toString()`: `Y-m-d H:i:s` and the zone name.
    pub fn render(&self) -> Option<String> {
        let zone = self.timezone()?;
        Some(format!("{} {}", self.format(FORMAT)?, zone.name()))
    }
}

/// `prepareArray()`: adds the missing parts (`''`, or with
/// `force_valid_date` the current year (UTC), month/day 1, time 0).
pub fn prepare_array(array: &PhpArray, force_valid_date: bool, now: Timestamp) -> PhpArray {
    let mut out = array.clone();
    let defaults: [(&str, Value); 6] = if force_valid_date {
        [
            (
                "year",
                Value::str(&date_pad(Wall::from_micros(now.as_microsecond()).year, 4)),
            ),
            ("month", Value::Int(1)),
            ("day", Value::Int(1)),
            ("hour", Value::Int(0)),
            ("minute", Value::Int(0)),
            ("second", Value::Int(0)),
        ]
    } else {
        [
            ("year", Value::str("")),
            ("month", Value::str("")),
            ("day", Value::str("")),
            ("hour", Value::str("")),
            ("minute", Value::str("")),
            ("second", Value::str("")),
        ]
    };
    for (k, v) in defaults {
        if !out.contains_key(k) {
            out.insert(k, v);
        }
    }
    out
}

fn is_empty_string(v: Option<&Value>) -> bool {
    matches!(v, Some(Value::String(s)) if s.is_empty())
}

/// PHP `intval()`.
fn intval(v: Option<&Value>) -> i64 {
    match v {
        Some(Value::Int(i)) => *i,
        Some(Value::Float(f)) => {
            if f.is_finite() {
                *f as i64
            } else {
                0
            }
        }
        Some(Value::Bool(b)) => i64::from(*b),
        Some(Value::String(s)) => parse::leading_int(s),
        _ => 0,
    }
}

/// `DateTimePlus::arrayToISO($array, $force_valid_date)`.
pub fn array_to_iso(array: &PhpArray, force_valid_date: bool) -> String {
    let prepared = prepare_array(array, force_valid_date, Timestamp::now());
    array_to_iso_prepared(&prepared, force_valid_date)
}

fn array_to_iso_prepared(a: &PhpArray, force: bool) -> String {
    let mut out = String::new();
    if !is_empty_string(a.get("year")) {
        out = date_pad(intval(a.get("year")), 4);
        if force || !is_empty_string(a.get("month")) {
            out.push('-');
            out.push_str(&date_pad(intval(a.get("month")), 2));
            if force || !is_empty_string(a.get("day")) {
                out.push('-');
                out.push_str(&date_pad(intval(a.get("day")), 2));
            }
        }
    }
    if !is_empty_string(a.get("hour")) {
        if !(out.is_empty() || out == "0") {
            out.push('T');
        }
        out.push_str(&date_pad(intval(a.get("hour")), 2));
        if force || !is_empty_string(a.get("minute")) {
            out.push(':');
            out.push_str(&date_pad(intval(a.get("minute")), 2));
            if force || !is_empty_string(a.get("second")) {
                out.push(':');
                out.push_str(&date_pad(intval(a.get("second")), 2));
            }
        }
    }
    out
}

/// `DateTimePlus::datePad($value, $size)`: `sprintf("%0{$size}d", $value)`.
pub fn date_pad(value: i64, size: usize) -> String {
    if value < 0 {
        format!(
            "-{:0>width$}",
            value.unsigned_abs(),
            width = size.saturating_sub(1)
        )
    } else {
        format!("{value:0>size$}")
    }
}

/// PHP `empty()` for a value.
fn php_empty(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => true,
        Some(Value::Bool(b)) => !b,
        Some(Value::Int(i)) => *i == 0,
        Some(Value::Float(f)) => *f == 0.0,
        Some(Value::String(s)) => s.is_empty() || s == b"0",
        Some(Value::Array(a)) => a.is_empty(),
        Some(_) => false,
    }
}

/// `filter_var($v, FILTER_VALIDATE_INT)`.
fn validate_int(v: &Value) -> Option<i64> {
    match v {
        Value::Int(i) => Some(*i),
        Value::Bool(true) => Some(1),
        Value::Bool(false) | Value::Null => None,
        Value::Float(f) => {
            // The float is converted to a string first (precision 14).
            let s = crate::php::float_to_string(*f);
            validate_int(&Value::str(&s))
        }
        Value::String(s) => {
            let t = std::str::from_utf8(s).ok()?;
            let t = t.trim_matches(|c| matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0b'));
            let digits = t.strip_prefix(['+', '-']).unwrap_or(t);
            let ok = !digits.is_empty()
                && digits.bytes().all(|b| b.is_ascii_digit())
                && (digits == "0" || !digits.starts_with('0'));
            if !ok {
                return None;
            }
            t.parse::<i64>().ok()
        }
        _ => None,
    }
}

/// The string form of a value for `preg_match()`.
fn value_string(v: &Value) -> Vec<u8> {
    crate::php::to_php_string(v).unwrap_or_default()
}

/// PCRE `^(...)$`: `$` also matches before a final newline.
fn strip_final_newline(s: &[u8]) -> &[u8] {
    s.strip_suffix(b"\n").unwrap_or(s)
}

/// `checkArray()`: year, month, day are valid integers of a real date,
/// hour 0–23, minute and second 0–59 (as strings, one or two digits).
pub fn check_array(a: &PhpArray) -> bool {
    let mut ymd = [0i64; 3];
    for (i, key) in ["year", "month", "day"].into_iter().enumerate() {
        let v = a.get(key);
        if php_empty(v) {
            return false;
        }
        match v.and_then(validate_int) {
            Some(n) => ymd[i] = n,
            None => return false,
        }
    }
    let [y, m, d] = ymd;
    let valid_date = (1..=12).contains(&m)
        && (1..=32767).contains(&y)
        && d >= 1
        && d <= i64::from(days_in_month(y, m as u32));
    let mut valid_time = true;
    for key in ["hour", "minute", "second"] {
        let Some(v) = a.get(key) else {
            continue;
        };
        let s = value_string(v);
        let s = strip_final_newline(&s);
        let ok = match key {
            // ^([1-2][0-3]|[01]?[0-9])$
            "hour" => match s {
                [a, b] => {
                    ((b'1'..=b'2').contains(a) && (b'0'..=b'3').contains(b))
                        || ((*a == b'0' || *a == b'1') && b.is_ascii_digit())
                }
                [a] => a.is_ascii_digit(),
                _ => false,
            },
            // ^([0-5][0-9]|[0-9])$
            _ => match s {
                [a, b] => (b'0'..=b'5').contains(a) && b.is_ascii_digit(),
                [a] => a.is_ascii_digit(),
                _ => false,
            },
        };
        if !ok {
            valid_time = false;
        }
    }
    valid_date && valid_time
}
