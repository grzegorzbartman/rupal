//! `SysLog::log()` entries against PHP's for fixed inputs.
//!
//! `fixtures/syslog_entries.json` is the output of a `SysLog` subclass whose
//! `syslogWrapper()` records `[$level, $entry]`, run with `drush php:script`
//! on a scratch `standard` site with syslog installed (`$base_url` set to
//! `http://example.com/sub`; docs/guides/modules/syslog.md "Proofs").

// Integration test helpers may unwrap and panic.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::{Arc, Mutex};

use rupal_logger::{LogRecord, LogValue, RfcLogLevel};
use rupal_module_syslog::logger::{self, Settings, SyslogSink};

fn level(n: i64) -> RfcLogLevel {
    match n {
        0 => RfcLogLevel::Emergency,
        1 => RfcLogLevel::Alert,
        2 => RfcLogLevel::Critical,
        3 => RfcLogLevel::Error,
        4 => RfcLogLevel::Warning,
        5 => RfcLogLevel::Notice,
        6 => RfcLogLevel::Info,
        _ => RfcLogLevel::Debug,
    }
}

fn value(v: &serde_json::Value) -> LogValue {
    match v {
        serde_json::Value::String(s) => LogValue::Str(s.clone()),
        serde_json::Value::Number(n) => LogValue::Int(n.as_i64().unwrap()),
        serde_json::Value::Bool(b) => LogValue::Bool(*b),
        _ => LogValue::Null,
    }
}

fn cases() -> Vec<(String, LogRecord, i64, String)> {
    let raw = include_str!("fixtures/syslog_entries.json");
    let start = raw.find('[').unwrap();
    let data: serde_json::Value = serde_json::from_str(&raw[start..]).unwrap();
    data.as_array()
        .unwrap()
        .iter()
        .map(|case| {
            let context = case["context"]
                .as_object()
                .unwrap()
                .iter()
                .map(|(k, v)| (k.clone(), value(v)))
                .collect();
            let record = LogRecord {
                level: level(case["level"].as_i64().unwrap()),
                message: case["message"].as_str().unwrap().to_owned(),
                context,
                base_url: "http://example.com/sub".into(),
            };
            let out = &case["out"][0];
            (
                case["format"].as_str().unwrap().to_owned(),
                record,
                out[0].as_i64().unwrap(),
                out[1].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

#[test]
fn entries_equal_php() {
    let cases = cases();
    assert_eq!(cases.len(), 5);
    let mut equal = 0;
    for (format, record, php_level, php_entry) in &cases {
        assert_eq!(record.level as i64, *php_level);
        assert_eq!(
            &logger::format_entry(format, record),
            php_entry,
            "format {format}"
        );
        equal += 1;
    }
    eprintln!("syslog entries: {equal}/{} equal to PHP", cases.len());
}

#[derive(Default)]
struct Memory(Mutex<Vec<(String, i64, i64, String)>>);

impl SyslogSink for Memory {
    fn write(&self, identity: &str, facility: i64, level: i64, entry: &str) {
        self.0
            .lock()
            .unwrap()
            .push((identity.into(), facility, level, entry.into()));
    }
}

#[test]
fn log_writes_to_the_sink_with_identity_and_facility() {
    let (format, record, _, entry) = cases().remove(1);
    let sink = Arc::new(Memory::default());
    let settings = Settings {
        identity: Some("rupal-site".into()),
        facility: Some(152),
        format,
    };
    logger::log_with(&settings, &record, sink.as_ref());
    // No format, no identity or no facility: nothing (PHP returns early).
    for s in [
        Settings {
            format: String::new(),
            ..settings.clone()
        },
        Settings {
            identity: None,
            ..settings.clone()
        },
        Settings {
            facility: None,
            ..settings.clone()
        },
    ] {
        logger::log_with(&s, &record, sink.as_ref());
    }
    let written = sink.0.lock().unwrap().clone();
    assert_eq!(written, vec![("rupal-site".into(), 152, 7, entry)]);
}

#[test]
fn settings_from_config_and_default_facility() {
    let mut a = rupal_php_compat::PhpArray::new();
    a.insert("identity", rupal_php_compat::Value::str("drupal"));
    a.insert("facility", rupal_php_compat::Value::Int(128));
    a.insert(
        "format",
        rupal_php_compat::Value::str(
            "!base_url|!timestamp|!type|!ip|!request_uri|!referer|!uid|!link|!message",
        ),
    );
    let s = Settings::from_config(Some(&rupal_php_compat::Value::Array(a)));
    assert_eq!(s.identity.as_deref(), Some("drupal"));
    assert_eq!(s.facility, Some(128));
    // A missing config object (module not installed) logs nothing.
    assert_eq!(Settings::from_config(None).format, "");
    assert_eq!(logger::default_facility(), logger::LOG_LOCAL0);
    let list = logger::facility_list();
    assert_eq!(list.first(), Some(&(128, "LOG_LOCAL0".to_owned())));
    assert_eq!(list.last(), Some(&(184, "LOG_LOCAL7".to_owned())));
}

#[test]
fn datagram_is_glibc_format() {
    // 2023-11-14 22:13:20 UTC.
    assert_eq!(
        logger::datagram("drupal", 128, 3, "a|b", 1_700_000_000),
        "<131>Nov 14 22:13:20 drupal: a|b"
    );
    assert_eq!(
        logger::datagram("x", 152, 7, "m", 0),
        "<159>Jan  1 00:00:00 x: m"
    );
}

#[test]
fn strtr_takes_the_longest_key_and_does_not_rescan() {
    let p = |a: &str, b: &str| (a.to_owned(), b.to_owned());
    assert_eq!(
        logger::strtr("!a!ab", &[p("!a", "[!ab]"), p("!ab", "X")]),
        "[!ab]X"
    );
    assert_eq!(logger::strtr("hé!a", &[p("!a", "1")]), "hé1");
}
