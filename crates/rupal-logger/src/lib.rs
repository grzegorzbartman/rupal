//! Rupal logger: `RfcLogLevel`, `LogMessageParser` and the dblog writer
//! (`Drupal\dblog\Logger\DbLog`).
//!
//! The `watchdog` table keeps the PHP format: PHP
//! admin pages (`/admin/reports/dblog`) read it, so the `variables` column is
//! a PHP `serialize()` array, written with `rupal-php-compat`.

use rupal_database::schema::{
    ColumnSize, ColumnType, DefaultValue, FieldSpec, KeyColumn, TableSpec,
};
use rupal_database::{Connection, Value};
use rupal_php_compat::{ArrayKey, PhpArray, Value as Php};
use std::sync::Arc;

/// An error of the logger.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A database error.
    #[error(transparent)]
    Database(#[from] rupal_database::Error),
}

/// `RfcLogLevel` (RFC 5424 severities).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum RfcLogLevel {
    /// 0
    Emergency = 0,
    /// 1
    Alert = 1,
    /// 2
    Critical = 2,
    /// 3
    Error = 3,
    /// 4
    Warning = 4,
    /// 5
    Notice = 5,
    /// 6
    Info = 6,
    /// 7
    Debug = 7,
}

/// A placeholder value. PHP accepts scalars, `NULL` and `\Stringable`.
#[derive(Debug, Clone, PartialEq)]
pub enum LogValue {
    /// A string (or a `\Stringable` object).
    Str(String),
    /// A `TranslatableMarkup` of this source string, no arguments and no
    /// options (`$this->t('media item')`, `getSingularLabel()`): PHP stores
    /// the object, `O:48:"Drupal\Core\StringTranslation\TranslatableMarkup"`.
    Translatable(String),
    /// An integer.
    Int(i64),
    /// A float.
    Float(f64),
    /// A boolean.
    Bool(bool),
    /// `NULL` (deprecated in PHP, still stored).
    Null,
}

impl From<&str> for LogValue {
    fn from(s: &str) -> Self {
        LogValue::Str(s.to_owned())
    }
}
impl From<String> for LogValue {
    fn from(s: String) -> Self {
        LogValue::Str(s)
    }
}
impl From<i64> for LogValue {
    fn from(i: i64) -> Self {
        LogValue::Int(i)
    }
}
impl From<f64> for LogValue {
    fn from(f: f64) -> Self {
        LogValue::Float(f)
    }
}
impl From<bool> for LogValue {
    fn from(b: bool) -> Self {
        LogValue::Bool(b)
    }
}

impl LogValue {
    /// The value as PHP's string conversion prints it (`strtr()` of a
    /// placeholder): `1`/`''` for booleans, `''` for `NULL`.
    #[must_use]
    pub fn to_php_string(&self) -> String {
        match self {
            LogValue::Str(s) | LogValue::Translatable(s) => s.clone(),
            LogValue::Int(i) => i.to_string(),
            LogValue::Float(f) => rupal_php_compat::float_to_string(*f),
            LogValue::Bool(true) => "1".into(),
            LogValue::Bool(false) | LogValue::Null => String::new(),
        }
    }

    fn to_php(&self) -> Php {
        match self {
            LogValue::Str(s) => Php::str(s),
            LogValue::Translatable(s) => {
                let mut props = PhpArray::new();
                props.insert(ArrayKey::php(b"\0*\0string"), Php::str(s));
                props.insert(
                    ArrayKey::php(b"\0*\0arguments"),
                    Php::Array(PhpArray::new()),
                );
                props.insert(ArrayKey::php(b"\0*\0options"), Php::Array(PhpArray::new()));
                Php::Object(rupal_php_compat::PhpObject {
                    class: rupal_php_compat::ClassName::new(
                        "Drupal\\Core\\StringTranslation\\TranslatableMarkup",
                    ),
                    props,
                })
            }
            LogValue::Int(i) => Php::Int(*i),
            LogValue::Float(f) => Php::Float(*f),
            LogValue::Bool(b) => Php::Bool(*b),
            LogValue::Null => Php::Null,
        }
    }
}

/// The request data of a log entry (the context keys that
/// `LoggerChannel::log()` adds).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LogMeta {
    /// `channel` (the logger channel, `type` column).
    pub channel: String,
    /// `link` (HTML).
    pub link: String,
    /// `uid` of the current user.
    pub uid: i64,
    /// `request_uri`.
    pub request_uri: String,
    /// `referer`.
    pub referer: String,
    /// `ip` of the client.
    pub ip: String,
    /// `timestamp` (request time).
    pub timestamp: i64,
}

/// `LogMessageParser::parseMessagePlaceholders()`: converts PSR-3
/// placeholders (`{name}`) to `@name` and returns the message and the
/// placeholder values (keys starting with `@`, `%` or `:`), in context order.
pub fn parse_message_placeholders(
    message: &str,
    context: &[(String, LogValue)],
) -> (String, Vec<(String, LogValue)>) {
    let mut message = message.to_owned();
    let has_psr3 = match (message.find('{'), message.find('}')) {
        (Some(start), Some(end)) => end > start,
        _ => false,
    };
    if has_psr3 {
        message = replace_psr3(&message);
    }
    let mut variables: Vec<(String, LogValue)> = Vec::new();
    for (key, value) in context {
        let mut key = key.clone();
        if has_psr3 && message.contains(&format!("@{key}")) {
            key = format!("@{key}");
        }
        if key.starts_with(['@', '%', ':']) {
            match variables.iter_mut().find(|(k, _)| *k == key) {
                Some(slot) => slot.1 = value.clone(),
                None => variables.push((key, value.clone())),
            }
        }
    }
    (message, variables)
}

/// `preg_replace('/\{([^\{}]*)\}/U', '@$1', $message)`.
fn replace_psr3(message: &str) -> String {
    let mut out = String::with_capacity(message.len());
    let mut rest = message;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        match after.find(['{', '}']) {
            Some(i) if after.as_bytes().get(i) == Some(&b'}') => {
                out.push('@');
                out.push_str(&after[..i]);
                rest = &after[i + 1..];
            }
            _ => {
                out.push('{');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// PHP `serialize()` of the placeholder array (`variables` column).
pub fn serialize_variables(variables: &[(String, LogValue)]) -> Vec<u8> {
    let mut arr = PhpArray::new();
    for (k, v) in variables {
        arr.insert(ArrayKey::php(k.as_bytes()), v.to_php());
    }
    rupal_php_compat::serialize(&Php::Array(arr))
}

fn mb_substr(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

/// `Request::getUri()` of a request URI: the query normalized
/// (`Request::normalizeQueryString()`), an empty query dropped.
#[must_use]
pub fn request_uri(uri: &str) -> String {
    match uri.split_once('?') {
        Some((path, query)) => {
            let q = rupal_component::php::normalize_query_string(query);
            if q.is_empty() {
                path.to_owned()
            } else {
                format!("{path}?{q}")
            }
        }
        None => uri.to_owned(),
    }
}

/// `dblog_schema()['watchdog']`.
pub fn watchdog_schema() -> TableSpec {
    fn field(type_: ColumnType, d: &str) -> FieldSpec {
        FieldSpec {
            description: Some(d.to_owned()),
            ..FieldSpec::of(type_)
        }
    }
    TableSpec {
        description: Some("Table that contains logs of all system events.".into()),
        fields: vec![
            (
                "wid".into(),
                field(ColumnType::Serial, "Primary Key: Unique watchdog event ID.")
                    .not_null(true)
                    .size(ColumnSize::Big),
            ),
            (
                "uid".into(),
                field(
                    ColumnType::Int,
                    "The {users}.uid of the user who triggered the event.",
                )
                .unsigned(true)
                .not_null(true)
                .default_value(DefaultValue::Int(0)),
            ),
            (
                "type".into(),
                field(
                    ColumnType::VarcharAscii,
                    "Type of log message, for example \"user\" or \"page not found.\"",
                )
                .length(64)
                .not_null(true)
                .default_value(DefaultValue::Str(String::new())),
            ),
            (
                "message".into(),
                field(
                    ColumnType::Text,
                    "Text of log message to be passed into the t() function.",
                )
                .not_null(true)
                .size(ColumnSize::Big),
            ),
            (
                "variables".into(),
                field(
                    ColumnType::Blob,
                    "Serialized array of variables that match the message string and that is passed into the t() function.",
                )
                .not_null(true)
                .size(ColumnSize::Big),
            ),
            (
                "severity".into(),
                field(
                    ColumnType::Int,
                    "The severity level of the event; ranges from 0 (Emergency) to 7 (Debug)",
                )
                .unsigned(true)
                .not_null(true)
                .default_value(DefaultValue::Int(0))
                .size(ColumnSize::Tiny),
            ),
            (
                "link".into(),
                field(ColumnType::Text, "Link to view the result of the event.").not_null(false),
            ),
            (
                "location".into(),
                field(ColumnType::Text, "URL of the origin of the event.").not_null(true),
            ),
            (
                "referer".into(),
                field(ColumnType::Text, "URL of referring page.").not_null(false),
            ),
            (
                "hostname".into(),
                field(
                    ColumnType::VarcharAscii,
                    "Hostname of the user who triggered the event.",
                )
                .length(128)
                .not_null(true)
                .default_value(DefaultValue::Str(String::new())),
            ),
            (
                "timestamp".into(),
                field(ColumnType::Int, "Unix timestamp of when event occurred.")
                    .not_null(true)
                    .default_value(DefaultValue::Int(0))
                    .size(ColumnSize::Big),
            ),
        ],
        primary_key: vec![KeyColumn::new("wid")],
        indexes: vec![
            ("type".into(), vec![KeyColumn::new("type")]),
            ("uid".into(), vec![KeyColumn::new("uid")]),
            ("severity".into(), vec![KeyColumn::new("severity")]),
        ],
        ..TableSpec::default()
    }
}

/// One log call as `LoggerChannel::log()` hands it to each logger of the
/// `logger` service tag: the level, the message as the caller wrote it and
/// the context with the request keys (`uid`, `channel`, `link`,
/// `request_uri`, `referer`, `ip`, `timestamp`).
#[derive(Debug, Clone, PartialEq)]
pub struct LogRecord {
    /// `$level`.
    pub level: RfcLogLevel,
    /// `$message` (placeholders not replaced).
    pub message: String,
    /// `$context`: the caller's placeholders, then the request keys.
    pub context: Vec<(String, LogValue)>,
    /// `global $base_url` of the request (scheme and host of
    /// `request_uri`; Rupal sites have no base path).
    pub base_url: String,
}

impl LogRecord {
    /// The context value of `key` as PHP prints it (`''` when missing).
    #[must_use]
    pub fn context_str(&self, key: &str) -> String {
        self.context
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.to_php_string())
            .unwrap_or_default()
    }
}

/// The future of a [`LoggerRegistration`].
pub type LoggerFuture<'a> = std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send + 'a>>;

/// A logger of a module crate (a service with the `logger` tag, such as
/// syslog's `logger.syslog`). Every [`DbLog::log`] call passes its record to
/// each registration; the logger decides from the site's config whether it
/// writes (syslog: `syslog.settings` exists only while the module is
/// installed). Errors are the logger's own: a logger never fails the call.
#[derive(Debug)]
pub struct LoggerRegistration {
    /// The module that provides it.
    pub module: &'static str,
    /// `log($level, $message, $context)`.
    pub log: for<'a> fn(&'a Arc<Connection>, &'a LogRecord) -> LoggerFuture<'a>,
}

inventory::collect!(LoggerRegistration);

/// Calls every [`LoggerRegistration`] with `record`.
pub async fn dispatch(conn: &Arc<Connection>, record: &LogRecord) {
    for registration in inventory::iter::<LoggerRegistration> {
        (registration.log)(conn, record).await;
    }
}

/// `$base_url` from a request URI: `scheme://host[:port]` (empty when the
/// URI has no scheme).
#[must_use]
pub fn base_url_of(request_uri: &str) -> String {
    let Some(i) = request_uri.find("://") else {
        return String::new();
    };
    let rest = &request_uri[i + 3..];
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    request_uri[..i + 3 + end].to_owned()
}

/// The dblog logger (`logger.dblog`): writes `watchdog` rows like PHP.
#[derive(Debug, Clone)]
pub struct DbLog {
    conn: Arc<Connection>,
}

impl DbLog {
    /// A logger on `conn`. The `watchdog` table comes from the dblog module
    /// install ([`DbLog::install`]); `log()` does not make it.
    pub fn new(conn: Arc<Connection>) -> Self {
        Self { conn }
    }

    /// Makes the `watchdog` table (dblog `hook_schema()`), if it is missing.
    pub async fn install(&self) -> Result<(), Error> {
        if !self.conn.table_exists("watchdog").await? {
            self.conn
                .create_table("watchdog", &watchdog_schema())
                .await?;
        }
        Ok(())
    }

    /// `log($level, $message, $context)`. The location is
    /// `Request::getUri()`: the query string of `meta.request_uri` is
    /// normalized like Symfony (keys sorted, RFC 3986 encoding).
    /// `placeholders` are the context
    /// entries of the caller; `meta` the entries that `LoggerChannel` adds.
    /// Returns the new `wid`.
    pub async fn log(
        &self,
        level: RfcLogLevel,
        message: &str,
        placeholders: &[(String, LogValue)],
        meta: &LogMeta,
    ) -> Result<Option<i64>, Error> {
        let mut context: Vec<(String, LogValue)> = placeholders.to_vec();
        let request_uri = request_uri(&meta.request_uri);
        for (k, v) in [
            ("uid", LogValue::Int(meta.uid)),
            ("channel", LogValue::Str(meta.channel.clone())),
            ("link", LogValue::Str(meta.link.clone())),
            ("request_uri", LogValue::Str(request_uri.clone())),
            ("referer", LogValue::Str(meta.referer.clone())),
            ("ip", LogValue::Str(meta.ip.clone())),
            ("timestamp", LogValue::Int(meta.timestamp)),
        ] {
            if !context.iter().any(|(x, _)| x == k) {
                context.push((k.to_owned(), v));
            }
        }
        // The other loggers of the `logger` tag (syslog), with the
        // context that `LoggerChannel::log()` passes to every logger.
        let record = LogRecord {
            level,
            message: message.to_owned(),
            context: context.clone(),
            base_url: base_url_of(&request_uri),
        };
        dispatch(&self.conn, &record).await;
        let (message, variables) = parse_message_placeholders(message, &context);
        let mut q = self.conn.insert("watchdog");
        q.set([
            ("uid", Value::Int(meta.uid)),
            ("type", Value::from(mb_substr(&meta.channel, 64))),
            ("message", Value::from(message)),
            ("variables", Value::Bytes(serialize_variables(&variables))),
            ("severity", Value::Int(level as i64)),
            ("link", Value::from(meta.link.as_str())),
            ("location", Value::from(request_uri.as_str())),
            ("referer", Value::from(meta.referer.as_str())),
            ("hostname", Value::from(mb_substr(&meta.ip, 128))),
            ("timestamp", Value::Int(meta.timestamp)),
        ]);
        Ok(self.conn.execute_insert(&q).await?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn location_is_the_normalized_request_uri() {
        assert_eq!(
            request_uri(
                "http://ml-scratch/admin/content/node/delete?destination=/admin/content%3Ftitle%3Dvb&view_id=content&display_id=page_1"
            ),
            "http://ml-scratch/admin/content/node/delete?destination=%2Fadmin%2Fcontent%3Ftitle%3Dvb&display_id=page_1&view_id=content"
        );
        assert_eq!(request_uri("http://h/node/1"), "http://h/node/1");
        assert_eq!(request_uri("http://h/node/1?"), "http://h/node/1");
    }

    fn ctx(pairs: &[(&str, LogValue)]) -> Vec<(String, LogValue)> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), v.clone()))
            .collect()
    }

    /// The `variables` of PHP's media delete log row (media-scratch,
    /// `EntityDeleteFormTrait::logDeletionMessage()`).
    #[test]
    fn translatable_markup_variable_is_the_php_object() {
        let bytes = serialize_variables(&ctx(&[
            ("@entity-type", LogValue::Translatable("media item".into())),
            ("%label", "a.png".into()),
        ]));
        assert_eq!(
            bytes,
            b"a:2:{s:12:\"@entity-type\";O:48:\"Drupal\\Core\\StringTranslation\\TranslatableMarkup\":3:{s:9:\"\0*\0string\";s:10:\"media item\";s:12:\"\0*\0arguments\";a:0:{}s:10:\"\0*\0options\";a:0:{}}s:6:\"%label\";s:5:\"a.png\";}"
        );
    }

    #[test]
    fn psr3_placeholders_become_at_placeholders() {
        let (m, v) = parse_message_placeholders(
            "User {name} did %thing {a{b} {}",
            &ctx(&[
                ("name", "bob".into()),
                ("%thing", "x".into()),
                ("not", "y".into()),
            ]),
        );
        assert_eq!(m, "User @name did %thing {a@b @");
        assert_eq!(v, ctx(&[("@name", "bob".into()), ("%thing", "x".into())]));
    }

    #[test]
    fn no_closing_brace_means_no_psr3() {
        let (m, v) = parse_message_placeholders("x {a", &ctx(&[("a", "1".into())]));
        assert_eq!(m, "x {a");
        assert!(v.is_empty());
        assert_eq!(serialize_variables(&v), b"a:0:{}");
    }

    #[test]
    fn variables_are_php_serialized() {
        let v = ctx(&[
            ("@b", LogValue::Bool(true)),
            ("@n", LogValue::Null),
            ("@f", LogValue::Float(1.5)),
            ("@x", LogValue::Int(5)),
        ]);
        assert_eq!(
            serialize_variables(&v),
            b"a:4:{s:2:\"@b\";b:1;s:2:\"@n\";N;s:2:\"@f\";d:1.5;s:2:\"@x\";i:5;}"
        );
    }
}
