//! `ExceptionLoggingSubscriber`: the `page not found`
//! log entry of a 404 response. (`on403()` logs PHP exception details: class,
//! function, file and line; it is not ported.)

use std::sync::Arc;

use axum::extract::Request;
use axum::http::header;

use crate::HttpSite;

/// The request facts of a log entry (`LogMeta`), taken before the request
/// goes to the kernel.
#[derive(Debug, Clone, Default)]
pub(crate) struct LogRequest {
    /// `$request->getRequestUri()` (path and query as sent).
    request_uri: String,
    /// `$request->getUri()`.
    uri: String,
    /// The `Referer` header.
    referer: String,
    /// `getClientIp()`.
    ip: String,
    /// The current user.
    uid: u64,
}

impl LogRequest {
    pub(crate) fn of(req: &Request, uid: u64) -> Self {
        let facts = req.extensions().get::<crate::pipeline::RequestFacts>();
        let http_host = facts.map(|f| f.http_host.clone()).unwrap_or_default();
        let query = req
            .uri()
            .query()
            .map(|q| format!("?{q}"))
            .unwrap_or_default();
        Self {
            request_uri: req
                .uri()
                .path_and_query()
                .map_or_else(|| req.uri().path().to_owned(), |p| p.as_str().to_owned()),
            uri: format!("http://{http_host}{}{query}", req.uri().path()),
            referer: req
                .headers()
                .get(header::REFERER)
                .and_then(|v| v.to_str().ok())
                .unwrap_or_default()
                .to_owned(),
            ip: facts.map(|f| f.client_ip.clone()).unwrap_or_default(),
            uid,
        }
    }
}

/// `ExceptionLoggingSubscriber::on404()`: `$this->logger->get('page not
/// found')->warning('@uri', ['@uri' => $request->getRequestUri()])`.
pub(crate) async fn page_not_found(site: &Arc<HttpSite>, log: &LogRequest) {
    let db = rupal_logger::DbLog::new(Arc::clone(&site.conn));
    let timestamp = rupal_kernel::RequestContext::with(|c| c.time.request_time())
        .unwrap_or_else(|| site.time.request_time());
    let meta = rupal_logger::LogMeta {
        channel: "page not found".into(),
        link: String::new(),
        uid: i64::try_from(log.uid).unwrap_or(0),
        request_uri: log.uri.clone(),
        referer: log.referer.clone(),
        ip: log.ip.clone(),
        timestamp,
    };
    let vars = [(
        "@uri".to_owned(),
        rupal_logger::LogValue::Str(log.request_uri.clone()),
    )];
    let _ = db
        .log(rupal_logger::RfcLogLevel::Warning, "@uri", &vars, &meta)
        .await;
}

/// `ExceptionLoggingSubscriber::onError()`: the `php` entry of a 500
/// response (security review S-06). PHP logs `%type: @message in %function
/// (line %line of %file)`; Rupal has the message only.
pub(crate) async fn internal_error(site: &HttpSite, log: &LogRequest, detail: &str) {
    if !site.module_enabled("dblog") {
        return;
    }
    let db = rupal_logger::DbLog::new(Arc::clone(&site.conn));
    let timestamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0));
    let meta = rupal_logger::LogMeta {
        channel: "php".into(),
        link: String::new(),
        uid: i64::try_from(log.uid).unwrap_or(0),
        request_uri: log.uri.clone(),
        referer: log.referer.clone(),
        ip: log.ip.clone(),
        timestamp,
    };
    let vars = [(
        "@message".to_owned(),
        rupal_logger::LogValue::Str(detail.to_owned()),
    )];
    let _ = db
        .log(rupal_logger::RfcLogLevel::Error, "@message", &vars, &meta)
        .await;
}

/// A log entry of `channel` with the request facts of `log` (the current
/// user's `uid`): `\Drupal::logger($channel)->log()` from a request (the
/// cron access check). Written when dblog is enabled.
pub(crate) async fn log(
    site: &HttpSite,
    log: &LogRequest,
    channel: &str,
    level: rupal_logger::RfcLogLevel,
    message: &str,
) {
    if !site.module_enabled("dblog") {
        return;
    }
    let db = rupal_logger::DbLog::new(Arc::clone(&site.conn));
    // LoggerChannel::log(): `'timestamp' => time()` (the wall clock, also
    // under a parity clock; the cron journey proves it).
    let timestamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0));
    let meta = rupal_logger::LogMeta {
        channel: channel.into(),
        link: String::new(),
        uid: i64::try_from(log.uid).unwrap_or(0),
        request_uri: log.uri.clone(),
        referer: log.referer.clone(),
        ip: log.ip.clone(),
        timestamp,
    };
    let _ = db.log(level, message, &[], &meta).await;
}

impl LogRequest {
    /// The facts of the cron log rows (`rupal_cron::CronRequest`).
    pub(crate) fn cron_request(&self, http_host: &str) -> rupal_cron::CronRequest {
        rupal_cron::CronRequest {
            location: self.uri.clone(),
            referer: self.referer.clone(),
            ip: self.ip.clone(),
            base_url: format!("http://{http_host}"),
        }
    }
}
