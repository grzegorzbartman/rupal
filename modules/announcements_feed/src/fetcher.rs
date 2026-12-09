//! `AnnounceFetcher` and `Announcement`.
//!
//! The feed ("JSON Feed" 1.1) is fetched with the `http_client`, filtered to
//! drupal.org URLs and to the items whose `_drupalorg.version` constraint the
//! running Drupal version satisfies, and kept in `key_value_expire`
//! (`announcements_feed` / `announcements`) for `max_age` seconds. The row is
//! written in PHP `serialize()` format, so PHP Drupal on the same database
//! reads it (`docs/guides/data-formats.md`).

use std::sync::Arc;

use rupal_database::{Args, Connection, Value as DbValue};
use rupal_php_compat::{PhpArray, Value, serialize, unserialize};

/// A fetch error (PHP throws; the renderer shows an empty list).
#[derive(Debug)]
pub enum FeedError {
    /// The HTTP request failed (Guzzle exception).
    Http(String),
    /// The body has no `items` ("The feed format is not valid.").
    InvalidFormat,
    /// A database error.
    Database(String),
}

impl std::fmt::Display for FeedError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Http(m) => write!(f, "{m}"),
            Self::InvalidFormat => write!(f, "Invalid format"),
            Self::Database(m) => write!(f, "database: {m}"),
        }
    }
}

impl std::error::Error for FeedError {}

impl From<rupal_database::Error> for FeedError {
    fn from(e: rupal_database::Error) -> Self {
        Self::Database(e.to_string())
    }
}

impl From<rupal_config::ConfigError> for FeedError {
    fn from(e: rupal_config::ConfigError) -> Self {
        Self::Database(e.to_string())
    }
}

/// PHP `(int)` of a scalar.
pub(crate) fn to_int(v: &Value) -> i64 {
    match v {
        Value::Int(i) => *i,
        Value::Bool(b) => i64::from(*b),
        #[allow(clippy::cast_possible_truncation)]
        Value::Float(f) => *f as i64,
        Value::String(s) => {
            let s = String::from_utf8_lossy(s);
            let t = s.trim_start();
            let end = t
                .char_indices()
                .take_while(|(i, c)| c.is_ascii_digit() || (*i == 0 && (*c == '-' || *c == '+')))
                .count();
            t[..end].parse().unwrap_or(0)
        }
        _ => 0,
    }
}

/// PHP `(string)` of a scalar.
pub(crate) fn to_str(v: &Value) -> String {
    match v {
        Value::String(s) => String::from_utf8_lossy(s).into_owned(),
        Value::Int(i) => i.to_string(),
        Value::Float(f) => rupal_php_compat::float_to_string(*f),
        Value::Bool(true) => "1".into(),
        _ => String::new(),
    }
}

/// `announcements_feed.settings`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settings {
    /// `max_age`: seconds the feed is kept.
    pub max_age: i64,
    /// `cron_interval`: seconds between two cron fetches.
    pub cron_interval: i64,
    /// `limit`: the number of announcements shown (`?? 10`).
    pub limit: i64,
}

impl Settings {
    /// The active config (missing keys: 0, `limit` 10).
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn read(conn: &Connection) -> Result<Self, FeedError> {
        let storage = rupal_config::DatabaseStorage::cached(conn);
        let data = match storage.read("", "announcements_feed.settings").await? {
            Some(Value::Array(a)) => a,
            _ => PhpArray::new(),
        };
        let int = |k: &str| data.get(k).map(to_int);
        Ok(Self {
            max_age: int("max_age").unwrap_or(0),
            cron_interval: int("cron_interval").unwrap_or(0),
            limit: data
                .get("limit")
                .filter(|v| !matches!(v, Value::Null))
                .map_or(10, to_int),
        })
    }
}

fn bytes_of(v: DbValue) -> Option<Vec<u8>> {
    match v {
        DbValue::Bytes(b) => Some(b),
        DbValue::Str(s) => Some(s.into_bytes()),
        _ => None,
    }
}

/// A stored value: PHP `serialize()` data, or a Rupal JSON row.
fn decode(bytes: &[u8]) -> Option<Value> {
    if let Ok(v) = unserialize(bytes) {
        return Some(v);
    }
    serde_json::from_slice::<serde_json::Value>(bytes)
        .ok()
        .map(|j| rupal_keyvalue::json_to_php(&j))
}

/// A `key_value` collection in PHP format (`keyvalue` service).
#[derive(Debug, Clone)]
pub struct KeyValue<'c> {
    conn: &'c Connection,
    collection: String,
}

impl<'c> KeyValue<'c> {
    /// The collection `collection`.
    #[must_use]
    pub fn new(conn: &'c Connection, collection: &str) -> Self {
        Self {
            conn,
            collection: collection.to_owned(),
        }
    }

    /// `get($key)`.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn get(&self, name: &str) -> Result<Option<Value>, FeedError> {
        let mut args = Args::new();
        args.add(":c", self.collection.as_str());
        args.add(":n", name);
        let v = self
            .conn
            .fetch_field(
                "SELECT [value] FROM {key_value} WHERE [collection] = :c AND [name] = :n",
                &args,
            )
            .await?;
        Ok(v.and_then(bytes_of).and_then(|b| decode(&b)))
    }

    /// `set($key, $value)`.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn set(&self, name: &str, value: &Value) -> Result<(), FeedError> {
        let mut q = self.conn.merge("key_value");
        q.keys([
            ("collection", DbValue::from(self.collection.as_str())),
            ("name", DbValue::from(name)),
        ])
        .fields([("value", DbValue::Bytes(serialize(value)))]);
        self.conn.execute_merge(&q).await?;
        Ok(())
    }
}

/// The `announcements_feed` collection of `key_value_expire`
/// (`keyvalue.expirable`), PHP format.
#[derive(Debug, Clone)]
pub struct ExpirableStore<'c> {
    conn: &'c Connection,
    request_time: i64,
}

impl<'c> ExpirableStore<'c> {
    /// The collection at the request time `request_time`.
    #[must_use]
    pub fn new(conn: &'c Connection, request_time: i64) -> Self {
        Self { conn, request_time }
    }

    /// `get($key)`: a row that has not expired.
    ///
    /// # Errors
    ///
    /// A database error (a missing table reads as no row, like PHP).
    pub async fn get(&self, name: &str) -> Result<Option<Value>, FeedError> {
        let mut args = Args::new();
        args.add(":c", "announcements_feed");
        args.add(":n", name);
        args.add(":now", self.request_time);
        let v = match self
            .conn
            .fetch_field(
                "SELECT [value] FROM {key_value_expire} WHERE [expire] > :now AND [name] = :n AND [collection] = :c",
                &args,
            )
            .await
        {
            Ok(v) => v,
            // The error decides first: cron may make the table between the
            // read and the check (`Connection::missing_table`).
            Err(e) if self.conn.missing_table("key_value_expire", &e).await.unwrap_or(false) => {
                None
            }
            Err(e) => return Err(e.into()),
        };
        Ok(v.and_then(bytes_of).and_then(|b| decode(&b)))
    }

    /// `setWithExpire($key, $value, $expire)`.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn set_with_expire(
        &self,
        name: &str,
        value: &Value,
        expire: i64,
    ) -> Result<(), FeedError> {
        let mut q = self.conn.merge("key_value_expire");
        q.keys([
            ("collection", DbValue::from("announcements_feed")),
            ("name", DbValue::from(name)),
        ])
        .fields([
            ("value", DbValue::Bytes(serialize(value))),
            ("expire", DbValue::Int(self.request_time + expire)),
        ]);
        self.conn.execute_merge(&q).await?;
        Ok(())
    }
}

/// One announcement of the feed (`Announcement`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Announcement {
    /// `id`.
    pub id: String,
    /// `title`.
    pub title: String,
    /// `url`.
    pub url: String,
    /// `date_modified`.
    pub date_modified: String,
    /// `date_published`.
    pub date_published: String,
    /// `content_html`.
    pub content_html: String,
    /// `_drupalorg.version`.
    pub version: String,
    /// `_drupalorg.featured`.
    pub featured: bool,
}

impl Announcement {
    /// The object of a stored item.
    #[must_use]
    pub fn from_item(item: &PhpArray) -> Self {
        let s = |k: &str| item.get(k).map(to_str).unwrap_or_default();
        let drupalorg = item.get("_drupalorg").and_then(Value::as_array);
        let d = |k: &str| drupalorg.and_then(|a| a.get(k)).cloned();
        Self {
            id: s("id"),
            title: s("title"),
            url: s("url"),
            date_modified: s("date_modified"),
            date_published: s("date_published"),
            content_html: s("content_html"),
            version: d("version").map(|v| to_str(&v)).unwrap_or_default(),
            featured: d("featured").is_some_and(|v| to_int(&v) != 0),
        }
    }

    /// `getContent()`: the content without markup (`strip_tags()`).
    #[must_use]
    pub fn content(&self) -> String {
        rupal_token::strip_tags(&self.content_html)
    }

    /// `getDatePublishedTimestamp()`: `date_published` read with `DATE_ATOM`.
    #[must_use]
    pub fn date_published_timestamp(&self) -> Option<i64> {
        rupal_component::datetime::DateTimePlus::create_from_format(
            "Y-m-d\\TH:i:sP",
            &self.date_published,
            None,
            &rupal_component::datetime::Settings::default(),
        )
        .ok()
        .and_then(|d| d.timestamp())
    }

    /// The Twig value of the object: its properties and the getters that the
    /// templates call (`content`, `datePublishedTimestamp`).
    #[must_use]
    pub fn twig_value(&self) -> Value {
        let mut a = PhpArray::new();
        a.insert("id", Value::str(&self.id));
        a.insert("title", Value::str(&self.title));
        a.insert("url", Value::str(&self.url));
        a.insert("date_modified", Value::str(&self.date_modified));
        a.insert("date_published", Value::str(&self.date_published));
        a.insert("content_html", Value::str(&self.content_html));
        a.insert("version", Value::str(&self.version));
        a.insert("featured", Value::Bool(self.featured));
        a.insert("content", Value::str(&self.content()));
        a.insert(
            "datePublishedTimestamp",
            self.date_published_timestamp()
                .map_or(Value::Null, Value::Int),
        );
        Value::Array(a)
    }
}

/// `AnnounceFetcher::validateUrl()`: a drupal.org URL.
#[must_use]
pub fn validate_url(url: &str) -> bool {
    if url.is_empty() {
        return false;
    }
    let Some(host) = url_host(url) else {
        return false;
    };
    // '/^([a-zA-Z0-9][a-zA-Z0-9\-_]*\.)?drupal\.org$/'
    let Some(rest) = host.strip_suffix("drupal.org") else {
        return false;
    };
    if rest.is_empty() {
        return true;
    }
    let Some(label) = rest.strip_suffix('.') else {
        return false;
    };
    let mut chars = label.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphanumeric())
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// `parse_url($url, PHP_URL_HOST)` of an absolute URL.
fn url_host(url: &str) -> Option<&str> {
    let (_, rest) = url.split_once("://")?;
    let authority = rest.split(['/', '?', '#']).next()?;
    let host_port = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    let host = match host_port.rsplit_once(':') {
        Some((h, p)) if p.chars().all(|c| c.is_ascii_digit()) => h,
        _ => host_port,
    };
    (!host.is_empty()).then_some(host)
}

/// `AnnounceFetcher::isRelevantItem()`.
#[must_use]
pub fn is_relevant_item(version: &str) -> bool {
    !version.is_empty()
        && version != "0"
        && crate::semver::satisfies(rupal_page::site::DRUPAL_VERSION, version)
}

/// `Json::decode()` of the body, the `items` check and the filter: the array
/// that `fetch()` stores (keys of `array_filter()` kept).
///
/// # Errors
///
/// [`FeedError::InvalidFormat`] when the body has no `items`.
pub fn filter_feed(body: &[u8]) -> Result<PhpArray, FeedError> {
    let decoded = serde_json::from_slice::<serde_json::Value>(body)
        .ok()
        .map(|j| rupal_keyvalue::json_to_php(&j));
    let items = match decoded {
        Some(Value::Array(a)) => match a.get("items") {
            None | Some(Value::Null) => return Err(FeedError::InvalidFormat),
            Some(Value::Array(items)) => items.clone(),
            Some(_) => PhpArray::new(),
        },
        _ => return Err(FeedError::InvalidFormat),
    };
    let mut out = PhpArray::new();
    for (k, item) in items.iter() {
        let Value::Array(a) = item else { continue };
        let url = a.get("url").map(to_str).unwrap_or_default();
        let version = a
            .get("_drupalorg")
            .and_then(Value::as_array)
            .and_then(|d| d.get("version"))
            .map(to_str)
            .unwrap_or_default();
        if validate_url(&url) && is_relevant_item(&version) {
            out.insert(k.clone(), item.clone());
        }
    }
    Ok(out)
}

/// The end of `fetch()`: `array_slice($announcements, 0, $limit)`, the
/// featured items after the others (`uasort()`, stable), the objects.
#[must_use]
pub fn select(stored: &PhpArray, limit: i64) -> Vec<Announcement> {
    let len = i64::try_from(stored.len()).unwrap_or(i64::MAX);
    // array_slice(): a negative length stops that many from the end.
    let take = if limit < 0 {
        (len + limit).max(0)
    } else {
        limit.min(len)
    };
    let mut items: Vec<Announcement> = stored
        .iter()
        .take(usize::try_from(take).unwrap_or(0))
        .filter_map(|(_, v)| v.as_array().map(Announcement::from_item))
        .collect();
    items.sort_by_key(|a| a.featured);
    items
}

/// Where a fetch error is logged (`logger.channel.announcements_feed`).
#[derive(Debug, Clone, Default)]
pub struct LogContext {
    /// The current user.
    pub uid: i64,
    /// `request_uri` (the absolute URL of the request).
    pub request_uri: String,
    /// The referer.
    pub referer: String,
    /// The client IP.
    pub ip: String,
}

impl LogContext {
    /// The context of a cron run outside a request.
    #[must_use]
    pub fn cron() -> Self {
        Self::default()
    }
}

/// `AnnounceFetcher`.
#[derive(Debug, Clone)]
pub struct Fetcher {
    /// The database.
    pub conn: Arc<Connection>,
    /// `http_client`.
    pub client: reqwest::Client,
    /// `%announcements_feed.feed_json_url%`.
    pub feed_url: String,
    /// `datetime.time` request time.
    pub request_time: i64,
    /// The log entry context.
    pub log: LogContext,
}

impl Fetcher {
    /// `fetch($force)`.
    ///
    /// # Errors
    ///
    /// The HTTP error or the format error (both logged first, like PHP).
    pub async fn fetch(&self, force: bool) -> Result<Vec<Announcement>, FeedError> {
        let settings = Settings::read(&self.conn).await?;
        let store = ExpirableStore::new(&self.conn, self.request_time);
        let mut stored = match store.get("announcements").await? {
            Some(Value::Array(a)) => Some(a),
            Some(Value::Null) | None => None,
            // PHP: a non-array value fails in array_slice().
            Some(_) => Some(PhpArray::new()),
        };
        if force || stored.is_none() {
            let body = match self.get_body().await {
                Ok(b) => b,
                Err((kind, message)) => {
                    self.log_error(
                        "%type: @message in %function (line %line of %file).",
                        &[
                            ("%type", kind.to_owned()),
                            ("@message", message.clone()),
                            (
                                "%function",
                                "GuzzleHttp\\Handler\\CurlFactory::createRejection()".into(),
                            ),
                            (
                                "%file",
                                "/var/www/html/vendor/guzzlehttp/guzzle/src/Handler/CurlFactory.php"
                                    .into(),
                            ),
                            ("%line", "0".into()),
                        ],
                    )
                    .await;
                    return Err(FeedError::Http(message));
                }
            };
            let filtered = match filter_feed(&body) {
                Ok(f) => f,
                Err(e) => {
                    self.log_error("The feed format is not valid.", &[]).await;
                    return Err(e);
                }
            };
            store
                .set_with_expire(
                    "announcements",
                    &Value::Array(filtered.clone()),
                    settings.max_age,
                )
                .await?;
            stored = Some(filtered);
        }
        Ok(select(&stored.unwrap_or_default(), settings.limit))
    }

    /// `$this->httpClient->get($this->feedUrl)->getBody()`: Guzzle throws on
    /// a connection error and on a 4xx/5xx status (`http_errors`).
    async fn get_body(&self) -> Result<Vec<u8>, (&'static str, String)> {
        let response = self.client.get(&self.feed_url).send().await.map_err(|e| {
            (
                "GuzzleHttp\\Exception\\ConnectException",
                format!("{e} for {}", self.feed_url),
            )
        })?;
        let status = response.status();
        if status.is_client_error() || status.is_server_error() {
            let kind = if status.is_client_error() {
                "GuzzleHttp\\Exception\\ClientException"
            } else {
                "GuzzleHttp\\Exception\\ServerException"
            };
            let label = if status.is_client_error() {
                "Client"
            } else {
                "Server"
            };
            return Err((
                kind,
                format!(
                    "{label} error: `GET {}` resulted in a `{} {}` response",
                    self.feed_url,
                    status.as_u16(),
                    status.canonical_reason().unwrap_or_default()
                ),
            ));
        }
        response.bytes().await.map(|b| b.to_vec()).map_err(|e| {
            (
                "GuzzleHttp\\Exception\\ConnectException",
                format!("{e} for {}", self.feed_url),
            )
        })
    }

    /// `$this->logger->error(...)` on the `announcements_feed` channel
    /// (only when the dblog `watchdog` table exists).
    async fn log_error(&self, message: &str, placeholders: &[(&str, String)]) {
        if !self.conn.table_exists("watchdog").await.unwrap_or(false) {
            return;
        }
        let db = rupal_logger::DbLog::new(Arc::clone(&self.conn));
        let vars: Vec<(String, rupal_logger::LogValue)> = placeholders
            .iter()
            .map(|(k, v)| ((*k).to_owned(), rupal_logger::LogValue::Str(v.clone())))
            .collect();
        let meta = rupal_logger::LogMeta {
            channel: "announcements_feed".into(),
            link: String::new(),
            uid: self.log.uid,
            request_uri: self.log.request_uri.clone(),
            referer: self.log.referer.clone(),
            ip: self.log.ip.clone(),
            timestamp: self.request_time,
        };
        let _ = db
            .log(rupal_logger::RfcLogLevel::Error, message, &vars, &meta)
            .await;
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const FEED: &[u8] = br#"{"version":"https://jsonfeed.org/version/1.1","items":[
      {"id":"1","title":"Old","content_html":"<p>a</p>","url":"https://www.drupal.org/a","date_modified":"2021-01-19T07:29:38+00:00","date_published":"2021-01-18T07:29:38+00:00","_drupalorg":{"featured":false,"version":"^10"}},
      {"id":"2","title":"Featured","content_html":"<p>Big <b>news</b></p>","url":"https://www.drupal.org/b","date_modified":"2021-01-19T07:29:38+00:00","date_published":"2021-01-18T07:29:38+00:00","_drupalorg":{"featured":true,"version":"^11 || ^12"}},
      {"id":"3","title":"Standard","content_html":"x","url":"https://drupal.org/c","date_modified":"2021-01-19T07:29:38+00:00","date_published":"2021-02-18T07:29:38+00:00","_drupalorg":{"featured":false,"version":">=12"}},
      {"id":"4","title":"Elsewhere","content_html":"x","url":"https://example.com/drupal.org","date_modified":"2021-01-19T07:29:38+00:00","date_published":"2021-01-18T07:29:38+00:00","_drupalorg":{"featured":false,"version":"^12"}},
      {"id":"5","title":"No version","content_html":"x","url":"https://www.drupal.org/e","date_modified":"2021-01-19T07:29:38+00:00","date_published":"2021-01-18T07:29:38+00:00","_drupalorg":{"featured":false,"version":""}}
    ]}"#;

    #[test]
    fn urls_follow_php() {
        assert!(validate_url("https://www.drupal.org/project/announce"));
        assert!(validate_url("https://drupal.org/x"));
        assert!(validate_url("http://new-site_1.drupal.org"));
        assert!(!validate_url("https://evil.com/drupal.org"));
        assert!(!validate_url("https://evildrupal.org/"));
        assert!(!validate_url("https://a.b.drupal.org/"));
        assert!(!validate_url("https://-x.drupal.org/"));
        assert!(!validate_url(""));
    }

    #[test]
    fn feed_is_filtered_with_keys_kept() {
        let f = filter_feed(FEED).unwrap();
        let keys: Vec<_> = f.iter().map(|(k, _)| k.clone()).collect();
        assert_eq!(
            keys,
            vec![
                rupal_php_compat::ArrayKey::Int(1),
                rupal_php_compat::ArrayKey::Int(2)
            ]
        );
        assert!(matches!(filter_feed(b"{}"), Err(FeedError::InvalidFormat)));
        assert!(matches!(
            filter_feed(b"nope"),
            Err(FeedError::InvalidFormat)
        ));
    }

    #[test]
    fn select_puts_featured_last_and_slices() {
        let f = filter_feed(FEED).unwrap();
        let s = select(&f, 10);
        assert_eq!(
            s.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(),
            ["3", "2"]
        );
        assert_eq!(select(&f, 1).len(), 1);
        assert_eq!(s[1].content(), "Big news");
        assert_eq!(s[1].date_published_timestamp(), Some(1_610_954_978));
    }
}
