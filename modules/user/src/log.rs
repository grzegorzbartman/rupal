//! The `user` logger channel (`logger.channel.user`) in `watchdog`.

use std::sync::Arc;

use rupal_page::{ControllerRequest, PageContext, RequestServices};

/// The request data of a log entry (`LoggerChannel::log()` context).
#[derive(Debug, Clone, Default)]
pub struct LogRequest {
    /// `request_uri` (the absolute URL of the request: `location`).
    pub location: String,
    /// The client IP (`hostname`).
    pub ip: String,
}

impl LogRequest {
    /// The log data of a controller request.
    pub fn of(page: &PageContext, req: &ControllerRequest) -> Self {
        Self {
            location: format!(
                "http://{}{}",
                rupal_page::form::http_host(page),
                req.request_uri
            ),
            ip: req.client_ip.clone(),
        }
    }
}

/// A `user` channel `info` entry (`$this->logger->info()`), written as user
/// `uid` (the current user when PHP logs it).
pub async fn info(
    services: &RequestServices,
    log: &LogRequest,
    uid: u64,
    message: &str,
    placeholders: &[(&str, String)],
) {
    entry(
        services,
        log,
        uid,
        rupal_logger::RfcLogLevel::Info,
        message,
        placeholders,
    )
    .await;
}

/// A `user` channel entry of `level`, written as user `uid`.
pub async fn entry(
    services: &RequestServices,
    log: &LogRequest,
    uid: u64,
    level: rupal_logger::RfcLogLevel,
    message: &str,
    placeholders: &[(&str, String)],
) {
    let db = rupal_logger::DbLog::new(Arc::clone(&services.conn));
    let vars: Vec<(String, rupal_logger::LogValue)> = placeholders
        .iter()
        .map(|(k, v)| ((*k).to_owned(), rupal_logger::LogValue::Str(v.clone())))
        .collect();
    let meta = rupal_logger::LogMeta {
        channel: "user".into(),
        link: String::new(),
        uid: i64::try_from(uid).unwrap_or(0),
        request_uri: log.location.clone(),
        referer: String::new(),
        ip: log.ip.clone(),
        timestamp: services.time.request_time(),
    };
    let _ = db.log(level, message, &vars, &meta).await;
}

/// `UserLoginForm`'s `user` channel: `notice()` entries as the anonymous
/// user of the login request (`validateFinal()`, `UserFloodSubscriber`).
#[derive(Clone)]
pub struct LoginLog {
    /// The services of the request.
    pub services: RequestServices,
    /// The request data of the entries.
    pub log: LogRequest,
}

impl std::fmt::Debug for LoginLog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LoginLog").field("log", &self.log).finish()
    }
}

#[async_trait::async_trait]
impl rupal_form::user::LoginLogger for LoginLog {
    async fn notice(&self, message: &str, variables: &[(&str, String)]) {
        entry(
            &self.services,
            &self.log,
            0,
            rupal_logger::RfcLogLevel::Notice,
            message,
            variables,
        )
        .await;
    }
}
