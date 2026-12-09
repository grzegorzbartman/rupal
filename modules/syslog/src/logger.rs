//! `Drupal\syslog\Logger\SysLog` (`logger.syslog`).
//!
//! [`format_entry`] is `SysLog::log()` up to the `syslog()` call: the
//! message placeholders (`LogMessageParser`, raw values, `strtr()`), then
//! the `syslog.settings:format` line with PHP's `!` variables. The entry
//! goes to a [`SyslogSink`]: by default [`DevLog`] (a datagram to
//! `/dev/log` in the format of glibc's `syslog()`); tests install a memory
//! sink with [`set_sink`].

use std::sync::{Arc, RwLock};

use rupal_database::Connection;
use rupal_logger::{LogRecord, LoggerFuture, LoggerRegistration};
use rupal_php_compat::Value;

/// `LOG_LOCAL0`: the facility that `syslog_install()` sets on Unix.
pub const LOG_LOCAL0: i64 = 128;
/// `LOG_USER`: the facility of systems without `LOG_LOCAL0` (Windows).
pub const LOG_USER: i64 = 8;

/// `defined('LOG_LOCAL0') ? LOG_LOCAL0 : LOG_USER`.
#[must_use]
pub fn default_facility() -> i64 {
    if cfg!(unix) { LOG_LOCAL0 } else { LOG_USER }
}

/// `SyslogHooks::facilityList()`: `LOG_LOCAL0` .. `LOG_LOCAL7`.
#[must_use]
pub fn facility_list() -> Vec<(i64, String)> {
    (0..8)
        .map(|i| (LOG_LOCAL0 + 8 * i, format!("LOG_LOCAL{i}")))
        .collect()
}

/// PHP `strtr($subject, $pairs)` with an array: at each position the
/// longest key that matches is replaced; replaced text is not searched
/// again. Empty keys are ignored.
#[must_use]
pub fn strtr(subject: &str, pairs: &[(String, String)]) -> String {
    let mut keys: Vec<&(String, String)> = pairs.iter().filter(|(k, _)| !k.is_empty()).collect();
    if keys.is_empty() {
        return subject.to_owned();
    }
    // Longest first; for equal keys the later pair wins (PHP array keys).
    keys.sort_by_key(|k| std::cmp::Reverse(k.0.len()));
    let mut out = String::with_capacity(subject.len());
    let mut i = 0;
    'scan: while i < subject.len() {
        let rest = &subject[i..];
        for (k, v) in &keys {
            if rest.starts_with(k.as_str()) {
                let value = pairs
                    .iter()
                    .rev()
                    .find(|(pk, _)| pk == k)
                    .map_or(v.as_str(), |(_, pv)| pv.as_str());
                out.push_str(value);
                i += k.len();
                continue 'scan;
            }
        }
        let ch = rest.chars().next().unwrap_or_default();
        out.push(ch);
        i += ch.len_utf8().max(1);
    }
    out
}

/// `SysLog::log()` without the `syslog()` call: the entry for `record` with
/// `format` (`syslog.settings:format`).
#[must_use]
pub fn format_entry(format: &str, record: &LogRecord) -> String {
    let (message, placeholders) =
        rupal_logger::parse_message_placeholders(&record.message, &record.context);
    let message = if placeholders.is_empty() {
        message
    } else {
        let pairs: Vec<(String, String)> = placeholders
            .iter()
            .map(|(k, v)| (k.clone(), v.to_php_string()))
            .collect();
        strtr(&message, &pairs)
    };
    let c = |k: &str| record.context_str(k);
    let pairs = [
        ("!base_url", record.base_url.clone()),
        ("!timestamp", c("timestamp")),
        ("!type", c("channel")),
        ("!ip", c("ip")),
        ("!request_uri", c("request_uri")),
        ("!referer", c("referer")),
        ("!severity", (record.level as i64).to_string()),
        ("!uid", c("uid")),
        ("!link", rupal_token::strip_tags(&c("link"))),
        ("!message", rupal_token::strip_tags(&message)),
    ]
    .map(|(k, v)| (k.to_owned(), v));
    strtr(format, &pairs)
}

/// Where `syslog()` writes: `openlog($identity, LOG_NDELAY, $facility)` then
/// `syslog($level, $entry)`.
pub trait SyslogSink: Send + Sync {
    /// Writes one entry.
    fn write(&self, identity: &str, facility: i64, level: i64, entry: &str);
}

/// The system logger: one datagram to `/dev/log` per entry, as glibc's
/// `syslog()` sends it (`<PRI>Mmm dd hh:mm:ss identity: entry`, PRI =
/// facility | level, the time in UTC). Nothing happens when the socket is
/// missing (PHP's `syslog()` fails silently too).
#[derive(Debug, Clone, Default)]
pub struct DevLog;

impl SyslogSink for DevLog {
    fn write(&self, identity: &str, facility: i64, level: i64, entry: &str) {
        let line = datagram(identity, facility, level, entry, now());
        #[cfg(unix)]
        {
            if let Ok(socket) = std::os::unix::net::UnixDatagram::unbound() {
                let _ = socket.send_to(line.as_bytes(), "/dev/log");
            }
        }
        #[cfg(not(unix))]
        let _ = line;
    }
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0))
}

/// The datagram of one entry at `time` (Unix seconds, UTC).
#[must_use]
pub fn datagram(identity: &str, facility: i64, level: i64, entry: &str, time: i64) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let days = time.div_euclid(86_400);
    let secs = time.rem_euclid(86_400);
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let name = usize::try_from(month - 1)
        .ok()
        .and_then(|m| MONTHS.get(m))
        .copied()
        .unwrap_or("Jan");
    format!(
        "<{}>{name} {day:>2} {:02}:{:02}:{:02} {identity}: {entry}",
        (facility & !7) | (level & 7),
        secs / 3600,
        secs % 3600 / 60,
        secs % 60,
    )
}

static SINK: RwLock<Option<Arc<dyn SyslogSink>>> = RwLock::new(None);

/// Replaces the sink of this process (`None`: [`DevLog`]). Tests use it to
/// collect the entries.
pub fn set_sink(sink: Option<Arc<dyn SyslogSink>>) {
    if let Ok(mut s) = SINK.write() {
        *s = sink;
    }
}

fn sink() -> Arc<dyn SyslogSink> {
    SINK.read()
        .ok()
        .and_then(|s| s.clone())
        .unwrap_or_else(|| Arc::new(DevLog))
}

/// The `syslog.settings` values that `SysLog` reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    /// `identity` (`None`: not set, no connection).
    pub identity: Option<String>,
    /// `facility` (`None`: not set, no connection).
    pub facility: Option<i64>,
    /// `format` (empty: nothing is logged).
    pub format: String,
}

impl Settings {
    /// From the config data (`None` when the object does not exist).
    #[must_use]
    pub fn from_config(data: Option<&Value>) -> Self {
        let get = |k: &str| match data {
            Some(Value::Array(a)) => a.get(k).cloned(),
            _ => None,
        };
        let text = rupal_page::context::php_text;
        Self {
            identity: get("identity")
                .filter(|v| !matches!(v, Value::Null))
                .map(|v| text(&v)),
            facility: get("facility").and_then(|v| match v {
                Value::Int(i) => Some(i),
                Value::String(_) => text(&v).trim().parse().ok(),
                _ => None,
            }),
            format: get("format").map(|v| text(&v)).unwrap_or_default(),
        }
    }
}

/// `SysLog::log()` with `settings`: writes the entry to `sink` unless the
/// format is empty or the identity or facility is not set.
pub fn log_with(settings: &Settings, record: &LogRecord, sink: &dyn SyslogSink) {
    if settings.format.is_empty() || settings.format == "0" {
        return;
    }
    let (Some(identity), Some(facility)) = (&settings.identity, settings.facility) else {
        return;
    };
    let entry = format_entry(&settings.format, record);
    sink.write(identity, facility, record.level as i64, &entry);
}

/// The registered logger: reads `syslog.settings` (absent while the module
/// is not installed) and writes to the process sink.
fn log<'a>(conn: &'a Arc<Connection>, record: &'a LogRecord) -> LoggerFuture<'a> {
    Box::pin(async move {
        let storage = rupal_config::DatabaseStorage::new(conn);
        let Ok(data) = storage.read("", "syslog.settings").await else {
            return;
        };
        let settings = Settings::from_config(data.as_ref());
        log_with(&settings, record, sink().as_ref());
    })
}

inventory::submit! {
    LoggerRegistration { module: "syslog", log }
}
