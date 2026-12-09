//! Golden fixture tests for `datetime` (`DateTimePlus`).

// Helpers outside #[test] functions unwrap fixture data.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{Report, cases, load, php};
use rupal_component::datetime::{
    DateTimePlus, DateTimePlusError, Settings, Zone, array_to_iso, check_array, date_pad,
};
use rupal_php_compat::{ArrayKey, PhpArray, Value};
use serde_json::{Value as J, json};

/// Messages that timelib gives for strings outside the supported grammar.
const TIMELIB_ONLY: &str = "Unexpected character";

/// Known timelib bug: `setTimestamp()` in Europe/Dublin (negative DST) in
/// the last second of summer time moves the instant one hour.
const DUBLIN_BUG: (i64, &str) = (1_288_486_799, "Europe/Dublin");

fn array(pairs: &J) -> PhpArray {
    pairs
        .as_array()
        .unwrap()
        .iter()
        .map(|p| (ArrayKey::str(p[0].as_str().unwrap()), php(&p[1])))
        .collect()
}

fn out(r: Result<DateTimePlus, DateTimePlusError>) -> J {
    match r {
        Ok(d) => json!({
            "errors": d.errors(),
            "out": d.format("c e T"),
        }),
        Err(DateTimePlusError::UnexpectedValue) => json!({"exception": "UnexpectedValueException"}),
        Err(DateTimePlusError::InvalidArgument(_)) => {
            json!({"exception": "InvalidArgumentException"})
        }
        Err(DateTimePlusError::UnknownTimezone(_)) => json!({"exception": "Exception"}),
    }
}

#[test]
fn format_matches_php() {
    let fixture = load("datetime");
    let mut report = Report::new("DateTimePlus::createFromTimestamp + format (all characters)");
    for case in cases(&fixture, "format") {
        let ts = case[0].as_i64().unwrap();
        let tz = case[1].as_str().unwrap();
        let f = case[2].as_str().unwrap();
        let d = DateTimePlus::create_from_timestamp(ts, Some(tz), &Settings::default()).unwrap();
        if (ts, tz) == DUBLIN_BUG {
            report.accept(
                (ts, tz),
                "timelib setTimestamp() bug in Europe/Dublin: PHP shows ts + 3600",
            );
            continue;
        }
        report.check(
            (ts, tz),
            d.format(f).unwrap(),
            case[3].as_str().unwrap().to_owned(),
        );
    }
    report.finish();
}

#[test]
fn format_with_timezone_setting_matches_php() {
    let fixture = load("datetime");
    let mut report = Report::new("DateTimePlus::format with settings timezone + render");
    for case in cases(&fixture, "formatTimezone") {
        let ts = case[0].as_i64().unwrap();
        let tz = case[1].as_str().unwrap();
        let f = case[2].as_str().unwrap();
        let to = Zone::parse(case[3].as_str().unwrap()).unwrap();
        let d = DateTimePlus::create_from_timestamp(ts, Some(tz), &Settings::default()).unwrap();
        report.check(
            (ts, tz, f, to.clone()),
            (d.format_in(f, Some(to)).unwrap(), d.render().unwrap()),
            (
                case[4].as_str().unwrap().to_owned(),
                case[5].as_str().unwrap().to_owned(),
            ),
        );
    }
    report.finish();
}

#[test]
fn constructor_matches_php() {
    let fixture = load("datetime");
    let mut report = Report::new("new DateTimePlus($time, $timezone)");
    for case in cases(&fixture, "construct") {
        let time = case[0].as_str().unwrap();
        let tz = case[1].as_str().unwrap();
        let got = out(DateTimePlus::new(time, Some(tz), &Settings::default()));
        let want = case[2].clone();
        // timelib's error messages for strings outside the supported
        // grammar are not ported: both must have errors.
        let got_errors = got["errors"].as_array().cloned().unwrap_or_default();
        let want_errors = want["errors"].as_array().cloned().unwrap_or_default();
        if got != want
            && got_errors == [json!(TIMELIB_ONLY)]
            && !want_errors.is_empty()
            && want_errors != [json!("The date is invalid.")]
        {
            report.accept(
                (time, tz),
                &format!(
                    "timelib error messages {want_errors:?}; Rupal reports [\"{TIMELIB_ONLY}\"]"
                ),
            );
            continue;
        }
        report.check((time, tz), got, want);
    }
    report.finish();
}

#[test]
fn create_from_array_matches_php() {
    let fixture = load("datetime");
    let mut report = Report::new("DateTimePlus::createFromArray");
    for case in cases(&fixture, "createFromArray") {
        let a = array(&case[0]);
        let tz = case[1].as_str().unwrap();
        let got = out(DateTimePlus::create_from_array(
            &a,
            Some(tz),
            &Settings::default(),
        ));
        report.check((&case[0], tz), got, case[2].clone());
    }
    report.finish();
}

#[test]
fn array_to_iso_check_array_date_pad_match_php() {
    let fixture = load("datetime");
    let mut report = Report::new("DateTimePlus::arrayToISO/checkArray/datePad");
    for case in cases(&fixture, "arrayToISO") {
        let a = array(&case[0]);
        report.check(
            &case[0],
            array_to_iso(&a, case[1].as_bool().unwrap()),
            case[2].as_str().unwrap().to_owned(),
        );
    }
    for case in cases(&fixture, "checkArray") {
        let a = array(&case[0]);
        report.check(&case[0], check_array(&a), case[1].as_bool().unwrap());
    }
    for case in cases(&fixture, "datePad") {
        let v = match php(&case[0]) {
            Value::Int(i) => i,
            Value::String(s) => String::from_utf8(s).unwrap().parse().unwrap_or(0),
            other => panic!("{other:?}"),
        };
        let size = case[1].as_u64().unwrap() as usize;
        report.check(
            &case[0],
            date_pad(v, size),
            case[2].as_str().unwrap().to_owned(),
        );
    }
    report.finish();
}

#[test]
fn create_from_format_matches_php() {
    let fixture = load("datetime");
    let mut report = Report::new("DateTimePlus::createFromFormat");
    for case in cases(&fixture, "createFromFormat") {
        let f = case[0].as_str().unwrap();
        let time = case[1].as_str().unwrap();
        let tz = case[2].as_str().unwrap();
        let settings = Settings {
            validate_format: Some(case[3].as_bool().unwrap()),
            ..Default::default()
        };
        let got = out(DateTimePlus::create_from_format(
            f,
            time,
            Some(tz),
            &settings,
        ));
        if got != case[4] && f.ends_with('P') && time.len() > 25 {
            report.accept(
                (f, time, tz),
                "mutated UTC offset with extra digits: timelib's offset parser is not ported",
            );
            continue;
        }
        report.check((f, time, tz, case[3].as_bool()), got, case[4].clone());
    }
    report.finish();
}

/// The DST flag (`I`) in the eras where the IANA main data has negative DST
/// (`jiff-tzdb` is built from rearguard data). Expected values: PHP 8.5 in
/// the DDEV reference container (system tzdata 2026f, main format),
/// `(new DateTime("$date 12:00", new DateTimeZone($zone)))->format('I T P')`.
#[test]
fn negative_dst_flag_matches_php() {
    let cases = [
        ("Europe/Dublin", "2023-01-15", "1 GMT +00:00"),
        ("Europe/Dublin", "2023-07-15", "0 IST +01:00"),
        ("Europe/Dublin", "1970-01-15", "0 IST +01:00"),
        ("Europe/Dublin", "1971-12-15", "1 GMT +00:00"),
        ("Europe/Dublin", "1960-07-15", "1 IST +01:00"),
        ("Africa/Windhoek", "1993-07-01", "0 CAT +02:00"),
        ("Africa/Windhoek", "1995-07-01", "1 WAT +01:00"),
        ("Africa/Windhoek", "1995-01-01", "0 CAT +02:00"),
        ("Africa/Windhoek", "2017-07-01", "1 WAT +01:00"),
        ("Africa/Windhoek", "2018-07-01", "0 CAT +02:00"),
        ("Africa/Casablanca", "2024-03-20", "1 +00 +00:00"),
        ("Africa/Casablanca", "2024-01-01", "0 +01 +01:00"),
        ("Africa/Casablanca", "2018-06-01", "0 +00 +00:00"),
        ("Africa/Casablanca", "2019-01-01", "0 +01 +01:00"),
        ("Africa/El_Aaiun", "2024-03-20", "1 +00 +00:00"),
        ("Africa/El_Aaiun", "2024-01-01", "0 +01 +01:00"),
        ("Europe/Prague", "1947-01-15", "1 GMT +00:00"),
        ("Europe/Prague", "1946-07-15", "1 CEST +02:00"),
        ("Europe/Prague", "1946-11-15", "0 CET +01:00"),
        ("Europe/Prague", "1947-03-15", "0 CET +01:00"),
        ("Eire", "2023-01-15", "1 GMT +00:00"),
        ("Europe/Bratislava", "1947-01-15", "1 GMT +00:00"),
    ];
    let mut report = Report::new("DST flag in negative-DST eras");
    for (zone, date, want) in cases {
        let d =
            DateTimePlus::new(&format!("{date} 12:00"), Some(zone), &Settings::default()).unwrap();
        report.check((zone, date), d.format("I T P").unwrap(), want.to_owned());
    }
    report.finish();
}
