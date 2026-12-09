//! The request pipeline: tower layers for the web server, the Drupal kernel
//! and the session middleware; the kernel events inside the handler.

use crate::HttpSite;
use crate::access::{self, AccessInput, Permissions, RouteAccess};
use crate::host::BAD_HOST_MESSAGE;
use crate::params::{self, ParamError};
use crate::static_files::{StaticDecision, content_type};
use axum::body::Body;
use axum::extract::{ConnectInfo, Request, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use rupal_routing::{MatchError, MatchRequest};
use rupal_session::{AccountInterface, RequestInfo, Session, UserSession};
use std::net::SocketAddr;
use std::sync::Arc;

/// An upper bound for form-urlencoded bodies even with `post_max_size = 0`
/// (no limit in PHP): 2 GiB.
const POST_BODY_LIMIT_CAP: usize = 2 * 1024 * 1024 * 1024;

/// Deletes the request's temporary upload files when the request ends.
struct UploadGuard(Arc<rupal_file::uploaded::UploadedFiles>);

impl Drop for UploadGuard {
    fn drop(&mut self) {
        crate::multipart::cleanup(&self.0);
    }
}

/// A PHP warning of the request startup (PHP's error log).
fn tracing_warning(message: &str) {
    eprintln!("rupal: warning: {message}");
}

/// The marker of a request that Rupal cannot answer yet (value: the route
/// name, or the PHP script path).
pub const NOT_IMPLEMENTED_HEADER: &str = "x-rupal-not-implemented";
/// What is missing: `controller`, `access: <keys>`, `param: <type>`, `php`.
pub const NOT_IMPLEMENTED_REASON_HEADER: &str = "x-rupal-not-implemented-reason";

/// The path info for Drupal (raw, percent-encoded), set by the web server layer.
#[derive(Debug, Clone)]
struct PathInfo(String);

/// The request facts that the session and the kernel need.
#[derive(Debug, Clone)]
pub(crate) struct RequestFacts {
    pub(crate) request: RequestInfo,
    /// `Request::getHttpHost()`: the host with a non-default port
    /// (absolute URLs, redirects).
    pub(crate) http_host: String,
    pub(crate) client_ip: String,
}

pub(crate) fn app(site: Arc<HttpSite>) -> axum::Router {
    // `.layer()` wraps: the last layer added is the outermost.
    axum::Router::new()
        .fallback(kernel)
        .layer(middleware::from_fn_with_state(
            Arc::clone(&site),
            session_layer,
        ))
        .layer(middleware::from_fn_with_state(
            Arc::clone(&site),
            crate::page_cache::page_cache_layer,
        ))
        .layer(middleware::from_fn_with_state(
            Arc::clone(&site),
            drupal_kernel_layer,
        ))
        .layer(middleware::from_fn_with_state(
            Arc::clone(&site),
            web_server_layer,
        ))
        .with_state(site)
}

// ---------------------------------------------------------------- web server

/// The web server: static files, deny rules, PHP scripts, `index.php`.
async fn web_server_layer(
    State(site): State<Arc<HttpSite>>,
    mut req: Request,
    next: Next,
) -> Response {
    // system.css_asset / system.js_asset before the static files:
    // Drupal themes only.
    #[cfg(feature = "drupal-themes")]
    if let Some(response) = crate::assets::handle(&site, &req) {
        return response;
    }
    // The embedded files of Rupal themes and the aggregates of Rupal's
    // libraries.
    if let Some(response) =
        crate::rupal_assets::handle(req.method(), req.uri().path(), req.uri().query())
    {
        return response;
    }
    let raw = req.uri().path().to_owned();
    let decision = match &site.files {
        Some(files) => files.decide(&raw),
        None => StaticDecision::Drupal(raw.clone()),
    };
    // A Rupal site root (no `index.php`) or no document root: Rupal's own
    // `/favicon.ico` and `/robots.txt` when the site has none. A Drupal docroot keeps the web server's answers.
    if site.files.as_ref().is_none_or(|f| f.is_rupal_root()) {
        match (raw.as_str(), &decision) {
            ("/favicon.ico", StaticDecision::Deny(404) | StaticDecision::Drupal(_)) => {
                return crate::rupal_assets::favicon(req.method());
            }
            ("/robots.txt", StaticDecision::Drupal(_)) => {
                return crate::rupal_assets::robots_txt(req.method());
            }
            _ => {}
        }
    }
    match decision {
        StaticDecision::Drupal(path) => {
            req.extensions_mut().insert(PathInfo(path));
            let response = next.run(req).await;
            final_exception(&site, &raw, response).await
        }
        StaticDecision::File(path) => serve_file(req.method(), req.headers(), &path).await,
        StaticDecision::Redirect(location) => {
            let location = match req.uri().query() {
                Some(q) => format!("{location}?{q}"),
                None => location,
            };
            let mut r = server_page(StatusCode::MOVED_PERMANENTLY);
            if let Ok(v) = HeaderValue::from_str(&location) {
                r.headers_mut().insert(header::LOCATION, v);
            }
            r
        }
        StaticDecision::PhpScript(script) => not_implemented(&script, "php"),
        StaticDecision::Deny(code) => {
            server_page(StatusCode::from_u16(code).unwrap_or(StatusCode::FORBIDDEN))
        }
    }
}

/// A file of the document root, like nginx's static and range modules: the
/// content type of `mime.types`, `Accept-Ranges: bytes` on the whole file,
/// and one byte range of a `Range` header (206 with `Content-Range`, 416
/// when no range is left; measured against the reference site's nginx). A
/// `Range` with several ranges (nginx: a `multipart/byteranges` 206), or
/// with `If-Range` (Rupal sends no validators), gets the whole file (RFC 9110
/// lets a server ignore it).
async fn serve_file(method: &Method, headers: &HeaderMap, path: &std::path::Path) -> Response {
    if method != Method::GET && method != Method::HEAD {
        return server_page(StatusCode::METHOD_NOT_ALLOWED);
    }
    match tokio::fs::read(path).await {
        Ok(bytes) => {
            let len = bytes.len() as u64;
            let range = if headers.contains_key(header::IF_RANGE) {
                ByteRange::Full
            } else {
                byte_range(
                    headers.get(header::RANGE).and_then(|v| v.to_str().ok()),
                    len,
                )
            };
            let mut r = match range {
                ByteRange::Full => {
                    let mut r = Response::new(Body::from(bytes));
                    // nginx sends it with the whole file only (not on a 206).
                    r.headers_mut()
                        .insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
                    r
                }
                ByteRange::Partial(start, end) => {
                    let part = usize::try_from(start)
                        .ok()
                        .zip(usize::try_from(end).ok())
                        .and_then(|(s, e)| bytes.get(s..=e))
                        .map(<[u8]>::to_vec)
                        .unwrap_or_default();
                    let mut r = (StatusCode::PARTIAL_CONTENT, part).into_response();
                    if let Ok(v) = HeaderValue::from_str(&format!("bytes {start}-{end}/{len}")) {
                        r.headers_mut().insert(header::CONTENT_RANGE, v);
                    }
                    r
                }
                ByteRange::Unsatisfiable => {
                    let mut r = server_page(StatusCode::RANGE_NOT_SATISFIABLE);
                    if let Ok(v) = HeaderValue::from_str(&format!("bytes */{len}")) {
                        r.headers_mut().insert(header::CONTENT_RANGE, v);
                    }
                    return r;
                }
            };
            r.headers_mut().insert(
                header::CONTENT_TYPE,
                HeaderValue::from_static(content_type(path)),
            );
            r
        }
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
            server_page(StatusCode::FORBIDDEN)
        }
        Err(_) => server_page(StatusCode::NOT_FOUND),
    }
}

/// The answer to a `Range` header for a file of `len` bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ByteRange {
    /// No range, or one that is not served as a range: the whole file.
    Full,
    /// The bytes `start..=end`.
    Partial(u64, u64),
    /// 416 Range Not Satisfiable.
    Unsatisfiable,
}

/// One `bytes=` range of a `Range` header (`a-b`, `a-`, `-n`), clamped to
/// the file like nginx (`ngx_http_range_parse()`: a range that starts past
/// the end or ends before its start leaves no range: 416). Malformed
/// headers, other units and several ranges are ignored (the whole file).
fn byte_range(header: Option<&str>, len: u64) -> ByteRange {
    let Some(spec) = header.and_then(|h| h.trim().strip_prefix("bytes=")) else {
        return ByteRange::Full;
    };
    if spec.contains(',') {
        return ByteRange::Full;
    }
    let Some((first, last)) = spec.trim().split_once('-') else {
        return ByteRange::Full;
    };
    let num = |s: &str| {
        let s = s.trim();
        (!s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
            .then(|| s.parse::<u64>().ok())
            .flatten()
    };
    match (first.trim().is_empty(), num(first), num(last)) {
        // `-n`: the last n bytes.
        (true, _, Some(n)) => {
            if n == 0 || len == 0 {
                ByteRange::Unsatisfiable
            } else {
                ByteRange::Partial(len.saturating_sub(n), len - 1)
            }
        }
        (false, Some(start), end) if last.trim().is_empty() || end.is_some() => {
            if start >= len {
                return ByteRange::Unsatisfiable;
            }
            match end {
                // nginx: an empty range (no range is left) is a 416.
                Some(end) if end < start => ByteRange::Unsatisfiable,
                Some(end) => ByteRange::Partial(start, end.min(len - 1)),
                None => ByteRange::Partial(start, len - 1),
            }
        }
        _ => ByteRange::Full,
    }
}

/// An error page of the web server (nginx style, `text/html`).
fn server_page(status: StatusCode) -> Response {
    let title = format!(
        "{} {}",
        status.as_u16(),
        status.canonical_reason().unwrap_or_default()
    );
    let body = format!(
        "<html>\r\n<head><title>{title}</title></head>\r\n<body>\r\n<center><h1>{title}</h1></center>\r\n<hr><center>rupal</center>\r\n</body>\r\n</html>\r\n"
    );
    let mut r = (status, body).into_response();
    r.headers_mut()
        .insert(header::CONTENT_TYPE, HeaderValue::from_static("text/html"));
    r
}

// ---------------------------------------------------------------- Drupal kernel

/// `DrupalKernel::handle()`: trusted host check, then one registry snapshot
/// and the request time for the whole request (task-local `RequestContext`).
/// The whole request, the router rebuild of its terminate step included,
/// runs in one cache tags scope: PHP's one `cache_tags.invalidator.checksum`
/// service, which invalidates a tag once per request.
async fn drupal_kernel_layer(
    State(site): State<Arc<HttpSite>>,
    req: Request,
    next: Next,
) -> Response {
    rupal_cache::CacheTagsScope::scope(drupal_kernel(site, req, next)).await
}

async fn drupal_kernel(site: Arc<HttpSite>, mut req: Request, next: Next) -> Response {
    let host_header = req
        .headers()
        .get(header::HOST)
        .map(|h| h.as_bytes().to_vec());
    let Some(host) = site.hosts.check(host_header.as_deref()) else {
        // DrupalKernel::handleException(): message, status, text/plain.
        let mut r = (StatusCode::BAD_REQUEST, BAD_HOST_MESSAGE).into_response();
        r.headers_mut()
            .insert(header::CONTENT_TYPE, HeaderValue::from_static("text/plain"));
        return r;
    };
    let client_ip = req
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map_or_else(|| "127.0.0.1".to_owned(), |c| c.0.ip().to_string());
    let port = host_header
        .as_deref()
        .and_then(|h| std::str::from_utf8(h).ok())
        .and_then(|h| h.trim().rsplit_once(':'))
        .map(|(_, p)| p)
        .filter(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()) && *p != "80");
    let http_host = match port {
        Some(p) => format!("{host}:{p}"),
        None => host.clone(),
    };
    req.extensions_mut().insert(RequestFacts {
        request: RequestInfo {
            host,
            base_path: String::new(),
            secure: false,
        },
        http_host,
        client_ip,
    });
    // One database scope per request: the request's
    // transactions pin a pool connection for this request only.
    let log_mode = query_log();
    let db = if log_mode == QueryLog::Sql {
        rupal_database::DatabaseScope::with_statement_log()
    } else {
        rupal_database::DatabaseScope::new()
    };
    let log = (log_mode != QueryLog::Off).then(|| format!("{} {}", req.method(), req.uri()));
    // And one entity memory cache (`entity.memory_cache`).
    // with the persistent entity cache (bin `entity`, Rupal's prefixed cache
    // IDs).
    let entities = if crate::page_cache::entity_cache_enabled() {
        rupal_entity::memory_cache::EntityMemoryCache::with_persistent_cache(
            crate::page_cache::entity_cache(&site),
        )
    } else {
        rupal_entity::memory_cache::EntityMemoryCache::new()
    };
    // And one memo of the calculated permissions (PHP's
    // `cache.access_policy_memory`).
    // And one memo of the config reads (PHP's `ConfigFactory` static cache
    // and `CachedStorage::$findByPrefixCache`).
    // And the recorder of the config changes that may need a router
    // rebuild (`setRebuildNeeded()`).
    let changes = site.config_changes();
    let request = Arc::clone(&db).run(entities.scope(rupal_access::PermissionsMemo::scope(
        rupal_config::ConfigMemo::scope(site.request_context().scope(next.run(req))),
    )));
    let mut response = match &changes {
        Some(changes) => changes.scope(request).await,
        None => request.await,
    };
    // `RouteBuilder::destruct()`: `rebuildIfNeeded()` at kernel terminate.
    // Rupal rebuilds before it answers: the redirect after a save finds the
    // new routes.
    if let Some(changes) = changes {
        site.rebuild_router_if_needed(&changes.take()).await;
    }
    // `FinishResponseSubscriber`'s `X-Generator`: a site on Rupal's themes
    // names Rupal (the page cache keeps PHP's value
    // in its stored responses).
    if site.rupal_site() && response.headers().contains_key("x-generator") {
        response
            .headers_mut()
            .insert("x-generator", HeaderValue::from_static(RUPAL_GENERATOR));
    }
    response
        .extensions_mut()
        .insert(QueryCount(db.query_count()));
    if let Some(request) = log {
        eprintln!(
            "rupal-query-log: {request} {} queries={}",
            response.status().as_u16(),
            db.query_count()
        );
        for sql in db.statements() {
            eprintln!("rupal-query-log:   {sql}");
        }
    }
    response
}

/// The number of database statements of a request until its response
/// (`DatabaseScope::query_count()`; a streamed BigPipe body's statements
/// come later), as a response extension: tests read it to bound the
/// statements of a page (`crates/rupal-cli/tests/page_queries.rs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QueryCount(pub u64);

/// The `X-Generator` header of a site on Rupal's themes (a site on Drupal's themes keeps PHP's `Drupal 12
/// (https://www.drupal.org)`).
pub(crate) const RUPAL_GENERATOR: &str = "Rupal";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum QueryLog {
    Off,
    Count,
    Sql,
}

/// `RUPAL_QUERY_LOG=1`: print the number of database statements of each
/// request to stderr; `RUPAL_QUERY_LOG=sql`: also each statement
/// (measurements; docs/guides/database.md).
fn query_log() -> QueryLog {
    static MODE: std::sync::OnceLock<QueryLog> = std::sync::OnceLock::new();
    *MODE.get_or_init(|| match std::env::var("RUPAL_QUERY_LOG").as_deref() {
        Ok("1") => QueryLog::Count,
        Ok("sql") => QueryLog::Sql,
        _ => QueryLog::Off,
    })
}

// ---------------------------------------------------------------- session

/// `http_middleware.session`: start the session from the cookie (lazy), run
/// the kernel, save the session and send `Set-Cookie`.
async fn session_layer(
    State(site): State<Arc<HttpSite>>,
    mut req: Request,
    next: Next,
) -> Response {
    let Some(facts) = req.extensions().get::<RequestFacts>().cloned() else {
        return next.run(req).await;
    };
    let cookies = parse_cookies(req.headers());
    let session = match site
        .sessions
        .start(&facts.request, |name| cookies.get(name).cloned())
        .await
    {
        Ok(s) => s,
        Err(e) => return internal_error(&e.to_string()),
    };
    req.extensions_mut().insert(Arc::clone(&session));
    let mut response = next.run(req).await;
    match site
        .sessions
        .save(&session, &facts.request, &facts.client_ip)
        .await
    {
        Ok(cookie) => {
            let now = rupal_kernel::RequestContext::with(|c| c.time.current_time())
                .unwrap_or_else(|| site.clock.now());
            if let Some(value) = cookie.header_value(now)
                && let Ok(v) = HeaderValue::from_str(&value)
            {
                response.headers_mut().append(header::SET_COOKIE, v);
            }
            response
        }
        Err(e) => internal_error(&e.to_string()),
    }
}

/// The `Cookie` headers as a map (values URL-decoded like PHP `$_COOKIE`;
/// the first cookie of a name wins).
pub(crate) fn parse_cookies(headers: &HeaderMap) -> std::collections::HashMap<String, String> {
    let mut out = std::collections::HashMap::new();
    for h in headers.get_all(header::COOKIE) {
        let Ok(text) = h.to_str() else { continue };
        for pair in text.split(';') {
            if let Some((k, v)) = pair.trim().split_once('=') {
                let v = String::from_utf8_lossy(&rupal_routing::url_decode(v.as_bytes(), true))
                    .into_owned();
                out.entry(k.to_owned()).or_insert(v);
            }
        }
    }
    out
}

// ---------------------------------------------------------------- kernel events

/// Why the kernel could not answer with a controller: one variant per PHP
/// exception class (mapped to a status by the exception subscribers).
#[derive(Debug)]
enum KernelException {
    /// `NotFoundHttpException` (no route, `ParamNotConvertedException`).
    NotFound(NotFound),
    /// `MethodNotAllowedHttpException` with the allowed methods.
    MethodNotAllowed(Vec<String>),
    /// `UnsupportedMediaTypeHttpException`.
    UnsupportedMediaType,
    /// `NotAcceptableHttpException` with the formats of the path's routes.
    NotAcceptable(Vec<String>),
    /// `AccessDeniedHttpException` for this route, with its message (the
    /// access result's reason).
    AccessDenied(String, String),
    /// Rupal has no port yet (route, reason).
    NotImplemented(String, String),
    /// A server error.
    Internal(String),
}

/// Why the router answers 404.
#[derive(Debug)]
enum NotFound {
    /// No route for the path (`CacheableResourceNotFoundException`: the
    /// `CacheableNotFoundHttpException` of `RouterListener`).
    NoRoutes,
    /// Routes for the path, none matched (`ResourceNotFoundException`).
    NoMatch,
    /// `ParamNotConvertedException` with its message.
    ParamNotConverted(String),
}

/// The kernel: the `kernel.request` listeners in priority order, the
/// controller, and the `kernel.exception` subscribers; then the user
/// module's `kernel.terminate` subscriber.
/// The request headers as `(lower-case name, value)` pairs.
pub(crate) fn header_pairs(headers: &axum::http::HeaderMap) -> Vec<(String, String)> {
    headers
        .iter()
        .map(|(n, v)| {
            (
                n.as_str().to_owned(),
                String::from_utf8_lossy(v.as_bytes()).into_owned(),
            )
        })
        .collect()
}

async fn kernel(State(site): State<Arc<HttpSite>>, mut req: Request) -> Response {
    let session = req.extensions().get::<Arc<Session>>().cloned();
    // AuthenticationSubscriber (priority 300): AuthenticationManager picks
    // the provider of the highest priority that applies; a module's provider
    // (basic_auth, priority 100) comes before the cookie provider (0).
    let headers = header_pairs(req.headers());
    let provider = rupal_page::auth::providers(|m| site.module_enabled(m))
        .into_iter()
        .find(|p| p.priority > 0 && (p.applies)(&headers));
    let account = if let Some(p) = provider {
        let client_ip = req
            .extensions()
            .get::<RequestFacts>()
            .map(|f| f.client_ip.clone())
            .unwrap_or_default();
        match (p.authenticate)(rupal_page::auth::AuthenticationRequest {
            conn: &site.conn,
            time: &site.time,
            headers: &headers,
            client_ip: &client_ip,
        })
        .await
        {
            Ok(Some(user)) => user,
            Ok(None) => UserSession::anonymous(),
            Err(e) => return internal_error(&e),
        }
    } else {
        match &session {
            Some(s) => match rupal_session::auth::user_from_session(&site.conn, s).await {
                Ok(Some(user)) => user,
                Ok(None) => UserSession::anonymous(),
                Err(e) => return internal_error(&e.to_string()),
            },
            None => UserSession::anonymous(),
        }
    };
    // LanguageRequestSubscriber (priority 255).
    let path = req
        .extensions()
        .get::<PathInfo>()
        .map_or_else(|| req.uri().path().to_owned(), |p| p.0.clone());
    let query = parse_query_pairs(req.uri().query().unwrap_or(""));
    let (host, port) = req
        .extensions()
        .get::<RequestFacts>()
        .map(|f| {
            let port = f
                .http_host
                .rsplit_once(':')
                .and_then(|(_, p)| p.parse::<u16>().ok())
                .unwrap_or(80);
            (f.request.host.clone(), port)
        })
        .unwrap_or_default();
    let accept_language = req
        .headers()
        .get(header::ACCEPT_LANGUAGE)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    let language = crate::language::negotiate(
        &site,
        &crate::language::LanguageRequest {
            path: &path,
            host: &host,
            port,
            query: &query,
            accept_language: accept_language.as_deref(),
        },
        &account,
    )
    .await;
    // LanguageNegotiationBrowser::getLangcode(): `page_cache_kill_switch->
    // trigger()` (the page cache key does not hold `Accept-Language`).
    if language.as_ref().is_some_and(|l| l.page_cache_kill)
        && let Some(cache) = req.extensions().get::<crate::page_cache::CacheRequest>()
    {
        cache.kill_switch.trigger();
    }
    // WorkspaceManager::getActiveWorkspace().
    let workspace = if site.module_enabled("workspaces") {
        match crate::workspaces::negotiate(&site, session.as_deref(), &account, &query).await {
            Ok(w) => w,
            Err(e) => return internal_error(&e),
        }
    } else {
        None
    };
    // The path alias repository and the menu tree storage read the
    // workspace's revisions (`WorkspacesAliasRepository`,
    // `WorkspacesMenuTreeStorage`):
    // `rupal_entity::workspaces::path_alias_base_query()`,
    // `crate::workspaces::menu_tree_storage()`.
    let current = Arc::new(std::sync::Mutex::new(None));
    let anonymous = account.id() == 0;
    let log_request = crate::exception_log::LogRequest::of(&req, account.id());
    let http_host = req
        .extensions()
        .get::<RequestFacts>()
        .map(|f| f.http_host.clone())
        .unwrap_or_default();
    req.extensions_mut().insert(KernelRequest {
        account,
        language: language.clone(),
        current: Arc::clone(&current),
        provider,
    });
    // TranslationManager::setDefaultLangcode(): the request's
    // `string_translation` service.
    let interface = language
        .as_ref()
        .map_or("en", |l| l.page.interface.as_str());
    let translation = rupal_page::locale::translation_manager(
        &site.conn,
        interface,
        |m| site.module_enabled(m),
        site.rupal_site(),
    )
    .await;
    let mut response = rupal_string_translation::scope_current(
        translation,
        Box::pin(rupal_entity::workspaces::scope(
            workspace,
            kernel_handle(State(Arc::clone(&site)), req),
        )),
    )
    .await;
    // ExceptionLoggingSubscriber::on404().
    if response.status() == StatusCode::NOT_FOUND && site.module_enabled("dblog") {
        crate::exception_log::page_not_found(&site, &log_request).await;
    }
    // ExceptionLoggingSubscriber::onError() (security review S-06).
    if let Some(InternalErrorDetail(detail)) = response.extensions().get() {
        crate::exception_log::internal_error(&site, &log_request, detail).await;
    }
    // AutomatedCron::onTerminate().
    crate::cron::on_terminate(&site, &log_request, &http_host).await;
    if let Some(session) = session
        && site.module_enabled("user")
    {
        update_last_access(&site, &session).await;
    }
    if let Some(language) = &language {
        // FinishResponseSubscriber: `Content-language` is the interface
        // language.
        if response.headers().contains_key(header::CONTENT_LANGUAGE)
            && let Ok(v) = HeaderValue::from_str(&language.page.interface)
        {
            response.headers_mut().insert(header::CONTENT_LANGUAGE, v);
        }
    }
    // ActiveLinkResponseFilter (anonymous HTML responses).
    let html = response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|c| c.to_ascii_lowercase().contains("text/html"));
    let facts = current
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone();
    if anonymous
        && html
        && let Some((current_path, is_front)) = facts
    {
        let url_language = language
            .as_ref()
            .map_or_else(|| "en".to_owned(), |l| l.page.url.clone());
        let (parts, body) = response.into_parts();
        let Ok(bytes) = axum::body::to_bytes(body, usize::MAX).await else {
            return internal_error("response body");
        };
        let text = String::from_utf8_lossy(&bytes);
        let filtered = rupal_page::active_link::set_link_active_class(
            &text,
            &current_path,
            is_front,
            &url_language,
            &query,
        );
        let mut parts = parts;
        parts.headers.remove(header::CONTENT_LENGTH);
        response = Response::from_parts(parts, Body::from(filtered));
    }
    response
}

/// What [`kernel`] found before the kernel handles the request.
#[derive(Clone)]
struct KernelRequest {
    /// The account of the session.
    account: UserSession,
    /// The negotiated languages (the language module).
    language: Option<rupal_page::language::NegotiatedLanguages>,
    /// `path.current` (without the leading `/`) and `isFrontPage()` of the
    /// main request, for the active link filter.
    current: Arc<std::sync::Mutex<Option<(String, bool)>>>,
    /// The module authentication provider that applied (basic_auth).
    provider: Option<&'static rupal_page::auth::AuthenticationProvider>,
}

/// `UserRequestSubscriber::onKernelTerminate()`: the current user's
/// `access` time when it is older than `session_write_interval` (180 s),
/// with the persistent entity cache item deleted (`resetCache()`). The
/// current user is the session's at the end of the request (a login
/// in this request counts, a logout does not).
async fn update_last_access(site: &HttpSite, session: &Session) {
    let uid = session.uid();
    if uid == 0 {
        return;
    }
    let now = site.time.request_time();
    let interval = site.settings.session_write_interval.unwrap_or(180);
    let uid = i64::try_from(uid).unwrap_or(i64::MAX);
    let updated = site
        .conn
        .query(
            "UPDATE {users_field_data} SET [access] = :now WHERE [uid] = :uid AND [access] < :limit",
            &rupal_database::args![":now" => now, ":uid" => uid, ":limit" => now - interval],
        )
        .await;
    if matches!(updated, Ok(r) if r.rows_affected > 0) {
        rupal_entity::memory_cache::reset_cache(&site.conn, "user", &[uid]).await;
    }
}

async fn kernel_handle(State(site): State<Arc<HttpSite>>, req: Request) -> Response {
    let path = req
        .extensions()
        .get::<PathInfo>()
        .map_or_else(|| req.uri().path().to_owned(), |p| p.0.clone());
    let Some(session) = req.extensions().get::<Arc<Session>>().cloned() else {
        return internal_error("no session");
    };
    let cache_request = req
        .extensions()
        .get::<crate::page_cache::CacheRequest>()
        .cloned()
        .unwrap_or_default();
    let Some(facts) = req.extensions().get::<RequestFacts>().cloned() else {
        return internal_error("no request facts");
    };
    // `getHost()` for page assembly; `getHttpHost()` (with a non-default
    // port) for absolute URLs and redirects.
    let host = facts.request.host.clone();
    let http_host = facts.http_host.clone();
    let raw_query = req.uri().query().unwrap_or("").to_owned();
    let query = parse_query(&raw_query);
    let method = req.method().as_str().to_owned();
    let content_type = req
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);

    // RedirectLeadingSlashesSubscriber (priority 1000): `//` anywhere in the
    // path info is a redirect to the path with merged slashes.
    if path.contains("//") {
        let mut merged = String::with_capacity(path.len());
        for c in path.chars() {
            if !(c == '/' && merged.ends_with('/')) {
                merged.push(c);
            }
        }
        let qs = if raw_query.is_empty() {
            String::new()
        } else {
            format!("?{raw_query}")
        };
        return redirect_response(
            StatusCode::FOUND,
            &format!("http://{http_host}{merged}{qs}"),
        );
    }

    let Some(kernel_request) = req.extensions().get::<KernelRequest>().cloned() else {
        return internal_error("no kernel request");
    };
    let router = site.routes.router();
    // Inbound path processors: decode (1000), language (300), front page (200).
    let mut processed = router.process_path(path.as_bytes());
    if let Some(language) = &kernel_request.language {
        processed = language.inbound.process_inbound(processed);
    }
    let is_front = processed == b"/";
    let query_string = raw_query.clone();
    // PathProcessorImageStyles also sets the stripped file as the `file`
    // query parameter: after the given query.
    let raw_query = match image_style_file(path.as_bytes(), &processed) {
        Some(file) => {
            let mut q = rupal_php_compat::PhpArray::new();
            q.insert("file", rupal_php_compat::Value::str(&file));
            let file_query = rupal_component::url_helper::build_query(&q);
            if raw_query.is_empty() {
                file_query
            } else {
                format!("{raw_query}&{file_query}")
            }
        }
        None => match system_files_file(path.as_bytes(), &processed) {
            // PathProcessorFiles: only when the query has no `file`.
            Some(file)
                if !parse_query_pairs(&raw_query)
                    .iter()
                    .any(|(k, _)| k == "file") =>
            {
                let mut q = rupal_php_compat::PhpArray::new();
                q.insert("file", rupal_php_compat::Value::str(&file));
                let file_query = rupal_component::url_helper::build_query(&q);
                if raw_query.is_empty() {
                    file_query
                } else {
                    format!("{raw_query}&{file_query}")
                }
            }
            _ => raw_query,
        },
    };
    let front = front_page(&site).await;
    if is_front {
        match &front {
            Some(front) => processed = front.clone().into_bytes(),
            None => return drupal_page(StatusCode::NOT_FOUND, "Page not found"),
        }
    }
    // AliasPathProcessor::processInbound() (priority 100): the system path of
    // an alias in the URL language.
    let url_language = kernel_request
        .language
        .as_ref()
        .map_or_else(|| "en".to_owned(), |l| l.page.url.clone());
    let loaded = if site.module_enabled("path_alias") {
        match rupal_page::path_alias::AliasMap::load(&site.conn).await {
            Ok(a) => Some(Arc::new(a)),
            Err(e) => return internal_error(&e.to_string()),
        }
    } else {
        None
    };
    let aliases = loaded.clone().filter(|a| !a.is_empty());
    // The outbound processor's view of the aliases: reloaded when the
    // request saves or deletes an alias (`AliasManager::cacheClear()`).
    let alias_cell = loaded.map(rupal_page::path_alias::AliasCell::new);
    if let Some(a) = &aliases
        && let Ok(p) = std::str::from_utf8(&processed)
    {
        processed = a.path_by_alias(p, &url_language).as_bytes().to_vec();
    }
    // PathMatcher::isFrontPage(): the current internal path is the front
    // page path (also for a direct request of `/node`).
    let is_front = front
        .as_deref()
        .is_some_and(|f| f.as_bytes() == processed.as_slice());

    // OptionsRequestSubscriber (priority 1000): the methods of all candidates.
    if method == "OPTIONS" {
        let candidates = router.provider().routes_by_path(&processed);
        let entries = router.provider().entries();
        if !candidates.is_empty() {
            let mut methods: Vec<&str> = Vec::new();
            for i in candidates {
                for m in entries[i].route.methods() {
                    if !methods.contains(&m.as_str()) {
                        methods.push(m);
                    }
                }
            }
            if !methods.contains(&"OPTIONS") {
                let mut r = StatusCode::OK.into_response();
                if let Ok(v) = HeaderValue::from_str(&methods.join(", ")) {
                    r.headers_mut().insert(header::ALLOW, v);
                }
                return r;
            }
        }
    }

    // AuthenticationSubscriber: the account that `kernel()` loaded.
    let account = kernel_request.account.clone();
    if let Ok(mut c) = kernel_request.current.lock() {
        *c = Some((
            String::from_utf8_lossy(&processed)
                .trim_start_matches('/')
                .to_owned(),
            is_front,
        ));
    }

    if site.debug_login && path.starts_with("/_rupal/debug/") {
        return debug_endpoint(&site, &session, &path, &query).await;
    }

    let format = query.get("_format").map(String::as_str);
    let content_langcode = kernel_request
        .language
        .as_ref()
        .map_or_else(|| "en".to_owned(), |l| l.page.content.clone());
    let log_request = crate::exception_log::LogRequest::of(&req, account.id());
    let result = route_and_access(
        &site,
        &session,
        &account,
        &content_langcode,
        &processed,
        &MatchRequest {
            path: &processed,
            method: &method,
            format,
            content_type: content_type.as_deref(),
        },
        &query,
        &raw_query,
        &log_request,
    )
    .await;
    // `$request->request`: the form-urlencoded or multipart body of a POST;
    // `$request->files`: the uploads.
    let limits = site.settings.upload_limits;
    let content_length = req
        .headers()
        .get(header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.trim().parse::<u64>().ok());
    let body_limit = if limits.post_max_size > 0 {
        usize::try_from(limits.post_max_size).unwrap_or(usize::MAX)
    } else {
        usize::MAX
    };
    let mut files = rupal_file::uploaded::UploadedFiles::new();
    // `$request->headers`.
    let headers: Vec<(String, String)> = req
        .headers()
        .iter()
        .map(|(n, v)| {
            (
                n.as_str().to_owned(),
                String::from_utf8_lossy(v.as_bytes()).into_owned(),
            )
        })
        .collect();
    // `$request->getContent()`: the raw body of a request whose body is not
    // a form (JSON:API documents, uploads as `application/octet-stream`).
    let form_body = content_type.as_deref().is_some_and(|c| {
        c.starts_with("application/x-www-form-urlencoded")
            || crate::multipart::boundary(c).is_some()
    });
    let mut content = Vec::new();
    let post = if !form_body && !matches!(method.as_str(), "GET" | "HEAD" | "OPTIONS") {
        if !crate::multipart::exceeds_post_max_size(content_length, &limits)
            && let Ok(body) =
                axum::body::to_bytes(req.into_body(), body_limit.min(POST_BODY_LIMIT_CAP)).await
        {
            content = body.to_vec();
        }
        rupal_php_compat::PhpArray::new()
    } else if method != "POST" {
        rupal_php_compat::PhpArray::new()
    } else if crate::multipart::exceeds_post_max_size(content_length, &limits) {
        // PHP reads nothing: empty `$_POST` and `$_FILES`; the form is shown
        // as if it was not submitted.
        tracing_warning(&crate::multipart::post_max_size_warning(
            content_length.unwrap_or(0),
            &limits,
        ));
        rupal_php_compat::PhpArray::new()
    } else if let Some(boundary) = content_type.as_deref().and_then(crate::multipart::boundary) {
        match axum::body::to_bytes(req.into_body(), body_limit).await {
            Ok(body) => {
                let parsed = crate::multipart::parse(&body, &boundary, &limits);
                for w in &parsed.warnings {
                    tracing_warning(w);
                }
                files = crate::multipart::store(parsed.files, &std::env::temp_dir());
                parsed.post
            }
            Err(_) => rupal_php_compat::PhpArray::new(),
        }
    } else if content_type
        .as_deref()
        .is_some_and(|c| c.starts_with("application/x-www-form-urlencoded"))
    {
        match axum::body::to_bytes(req.into_body(), body_limit.min(POST_BODY_LIMIT_CAP)).await {
            Ok(body) => rupal_component::php::parse_post_body(&body),
            Err(_) => rupal_php_compat::PhpArray::new(),
        }
    } else {
        rupal_php_compat::PhpArray::new()
    };
    // PHP deletes uploaded files that were not moved when the request ends.
    let files = Arc::new(files);
    let content = Arc::new(content);
    let _upload_guard = UploadGuard(Arc::clone(&files));
    let main = crate::page::MainRequest {
        path: std::str::from_utf8(&processed).unwrap_or(&path),
        query: parse_query_pairs(&raw_query),
        route: None,
        raw: rupal_php_compat::PhpArray::new(),
        session: Some(Arc::clone(&session)),
        host: &host,
        http_host: http_host.clone(),
        raw_parameters: Vec::new(),
        cache: cache_request,
        language: {
            let mut l = kernel_request
                .language
                .as_ref()
                .map(|l| l.page.clone())
                .unwrap_or_default();
            // The outbound AliasPathProcessor (priority 300) runs before
            // PathProcessorLanguage (100).
            if let Some(a) = &alias_cell {
                l.outbound.0.insert(
                    0,
                    Arc::new(rupal_page::path_alias::AliasPathProcessor {
                        aliases: a.clone(),
                        url_language: url_language.clone(),
                    }),
                );
            }
            l
        },
        aliases: aliases.clone(),
        path_info: path.clone(),
        query_string,
        sub_request_path: None,
        query_set: Vec::new(),
        is_front,
    };
    let request = |raw_parameters: rupal_php_compat::PhpArray| {
        std::sync::Arc::new(rupal_page::ControllerRequest {
            method: method.clone(),
            request_uri: if raw_query.is_empty() {
                path.clone()
            } else {
                format!("{path}?{raw_query}")
            },
            query: rupal_component::php::parse_str(raw_query.as_bytes()),
            post: post.clone(),
            files: Arc::clone(&files),
            client_ip: facts.client_ip.clone(),
            raw_parameters,
            headers: headers.clone(),
            content: Arc::clone(&content),
            services: rupal_page::RequestServices {
                settings: Arc::clone(&site.settings),
                conn: Arc::clone(&site.conn),
                session: Arc::clone(&session),
                sessions: Arc::clone(&site.sessions),
                csrf: Arc::clone(&site.csrf),
                time: Arc::clone(&site.time),
                request_info: facts.request.clone(),
                routes: site.page.as_ref().map_or_else(
                    || Arc::new(site.routes.router().provider().clone()),
                    |p| p.routes(),
                ),
                site_reload: site.reload.get().map(|h| Arc::clone(&h.0)),
                aliases: alias_cell.clone(),
            },
            enforced_response: Arc::default(),
        })
    };
    // A 405 on a path of API routes only: the API controller's error
    // document (JSON:API's EarlyFormatSetter).
    if let Err(KernelException::MethodNotAllowed(methods)) = &result
        && let Some(route) = crate::api::api_exception_route(&site, &processed, format)
        && let Some(r) = crate::api::dispatch(
            &site,
            crate::api::ApiCall {
                route_name: &route,
                account: &account,
                path: std::str::from_utf8(&processed).unwrap_or(&path),
                raw_query: &raw_query,
                http_host: &http_host,
                cache: &main.cache,
                request: request(rupal_php_compat::PhpArray::new()),
                exception: Some(rupal_page::api::ApiException {
                    status: 405,
                    // Symfony RouterListener::onKernelRequest().
                    message: format!(
                        "No route found for \"{method} http://{http_host}{path}\": Method Not Allowed (Allow: {})",
                        methods.join(", ")
                    ),
                    headers: vec![("allow".to_owned(), methods.join(", "))],
                }),
            },
        )
        .await
    {
        return r;
    }
    // A 415 of `ContentTypeHeaderMatcher` on a path of API routes only:
    // the JSON:API error document.
    if let Err(KernelException::UnsupportedMediaType) = &result
        && let Some(route) = crate::api::api_exception_route(&site, &processed, format)
        && let Some(r) = crate::api::dispatch(
            &site,
            crate::api::ApiCall {
                route_name: &route,
                account: &account,
                path: std::str::from_utf8(&processed).unwrap_or(&path),
                raw_query: &raw_query,
                http_host: &http_host,
                cache: &main.cache,
                request: request(rupal_php_compat::PhpArray::new()),
                exception: Some(rupal_page::api::ApiException {
                    status: 415,
                    message: match content_type.as_deref() {
                        Some(c) => format!("No route found that matches \"Content-Type: {c}\""),
                        None => "No \"Content-Type\" request header specified.".to_owned(),
                    },
                    headers: Vec::new(),
                }),
            },
        )
        .await
    {
        return r;
    }
    // AuthenticationSubscriber::onKernelRequestFilterProvider(): a provider
    // that is not global only on routes whose `_auth` names it.
    const PROVIDER_NOT_ALLOWED: &str =
        "The used authentication method is not allowed on this route.";
    let accepted = |route: &str| {
        kernel_request.provider.is_none_or(|p| {
            site.routes
                .router()
                .provider()
                .route_by_name(route)
                .is_some_and(|e| rupal_page::auth::route_accepts(&e.route, p))
        })
    };
    let result = match result {
        Ok((route, raw)) => {
            if accepted(&route) {
                Ok((route, raw))
            } else {
                Err(KernelException::AccessDenied(
                    route,
                    PROVIDER_NOT_ALLOWED.to_owned(),
                ))
            }
        }
        // onExceptionAccessDenied() (priority 80): a route access denial of a
        // request whose provider the route does not accept gets the
        // provider filter's message.
        Err(KernelException::AccessDenied(route, _)) if !accepted(&route) => Err(
            KernelException::AccessDenied(route, PROVIDER_NOT_ALLOWED.to_owned()),
        ),
        Err(e) => Err(e),
    };
    // `$request->getRequestFormat()` after RequestFormatRouteFilter: the
    // `_format` of the query, else the only format of the path's routes.
    // JSON:API (`api_json`) keeps its own error handling: its paths answer as before.
    let request_format = match site.routes.router().request_format(
        &processed,
        &MatchRequest {
            path: &processed,
            method: &method,
            format,
            content_type: content_type.as_deref(),
        },
    ) {
        f if f == "api_json" => format.unwrap_or("html").to_owned(),
        f => f,
    };
    match result {
        Ok((route, raw)) => {
            // API controllers answer with their own response.
            if let Some(r) = crate::api::dispatch(
                &site,
                crate::api::ApiCall {
                    route_name: &route,
                    account: &account,
                    path: std::str::from_utf8(&processed).unwrap_or(&path),
                    raw_query: &raw_query,
                    http_host: &http_host,
                    cache: &main.cache,
                    request: request(raw.clone()),
                    exception: None,
                },
            )
            .await
            {
                return r;
            }
            let format = format.unwrap_or("html");
            // A views `rest_export` display answers its data formats
            // through the views controller (`CacheableResponse`).
            let data_display = site
                .routes
                .router()
                .provider()
                .route_by_name(&route)
                .is_some_and(|e| {
                    e.route
                        .option("_view_display_plugin_id")
                        .and_then(rupal_php_compat::Value::as_str)
                        == Some("rest_export")
                });
            // MainContentViewSubscriber: a controller's render array in a
            // data format is a 406.
            if !matches!(format, "html" | "api_json")
                && !data_display
                && site
                    .routes
                    .router()
                    .provider()
                    .route_by_name(&route)
                    .is_some_and(|e| {
                        crate::format_exception::returns_render_array(&e.route, &method)
                    })
            {
                return crate::format_exception::response(
                    &site,
                    &account,
                    &main.cache,
                    &method,
                    format,
                    crate::format_exception::render_array_not_acceptable(),
                )
                .await;
            }
            if (format != "html" && !data_display)
                || !matches!(method.as_str(), "GET" | "HEAD" | "POST")
                || site.page.is_none()
            {
                return not_implemented(&route, "controller");
            }
            // CommentController::commentPermalink(): the host entity's page
            // with `?page=<getDisplayOrdinal()>` as a sub-request.
            if route == "entity.comment.canonical" && site.module_enabled("comment") {
                return comment_permalink(&site, &account, main, &raw, request(raw.clone())).await;
            }
            let main = crate::page::MainRequest {
                route: Some(route.as_str()),
                raw_parameters: raw
                    .iter()
                    .map(|(k, v)| {
                        (
                            String::from_utf8_lossy(&k.to_php_string()).into_owned(),
                            access::php_text(v),
                        )
                    })
                    .collect(),
                raw: raw.clone(),
                ..main
            };
            page_response(
                &site,
                &account,
                main,
                &route,
                StatusCode::OK,
                &route,
                request(raw),
            )
            .await
        }
        Err(KernelException::NotFound(_)) if request_format == "html" && site.page.is_some() => {
            // The router's 404: the dynamic page cache never saw the request.
            if let Some(r) = fast_404(&site, &main, "UNCACHEABLE (404)").await {
                return r;
            }
            page_response(
                &site,
                &account,
                main,
                "system.404",
                StatusCode::NOT_FOUND,
                "system.404",
                request(rupal_php_compat::PhpArray::new()),
            )
            .await
        }
        Err(KernelException::AccessDenied(route, _))
            if request_format == "html"
                && site.page.is_some()
                && !(site.module_enabled("user")
                    && access_denied_redirect(&route, &account).is_some())
                && csrf_confirm_redirect(&site, &route).is_none() =>
        {
            let main = crate::page::MainRequest {
                route: Some(route.as_str()),
                ..main
            };
            page_response(
                &site,
                &account,
                main,
                "system.403",
                StatusCode::FORBIDDEN,
                &route,
                request(rupal_php_compat::PhpArray::new()),
            )
            .await
        }
        // RequestFormatRouteFilter's 406 of an HTML request: the system.4xx
        // page with the alternate links.
        Err(KernelException::NotAcceptable(formats))
            if request_format == "html" && site.page.is_some() =>
        {
            let mut r = page_response(
                &site,
                &account,
                main,
                "system.4xx",
                StatusCode::NOT_ACCEPTABLE,
                "system.4xx",
                request(rupal_php_compat::PhpArray::new()),
            )
            .await;
            if !formats.is_empty()
                && let Ok(v) = HeaderValue::from_str(&crate::format_exception::alternate_links(
                    &http_host, &path, &raw_query, &formats,
                ))
            {
                r.headers_mut().insert(header::LINK, v);
            }
            r
        }
        // The exception subscribers of the data formats.
        Err(e)
            if !matches!(request_format.as_str(), "html" | "api_json")
                && !matches!(
                    e,
                    KernelException::NotImplemented(..) | KernelException::Internal(_)
                ) =>
        {
            let referer = headers
                .iter()
                .find(|(n, _)| n == "referer")
                .map(|(_, v)| v.as_str());
            let mut fe = format_exception_of(
                &e,
                &method,
                &http_host,
                &path,
                &raw_query,
                referer,
                content_type.as_deref(),
            );
            // AuthenticationSubscriber::onExceptionSendChallenge() (priority
            // 75): basic_auth's 401 on a route that accepts it.
            if let KernelException::AccessDenied(route, _) = &e
                && let Some(entry) = site.routes.router().provider().route_by_name(route)
                && let Ok(Some(challenge)) =
                    rupal_page::auth::challenge(&site.conn, &headers, &entry.route).await
            {
                fe = crate::format_exception::FormatException::routing(
                    StatusCode::UNAUTHORIZED,
                    "No authentication credentials provided.",
                    true,
                )
                .header("www-authenticate", challenge);
            }
            crate::format_exception::response(
                &site,
                &account,
                &main.cache,
                &method,
                &request_format,
                fe,
            )
            .await
        }
        Err(e) => {
            let access_denied = matches!(e, KernelException::AccessDenied(..));
            let r = exception_response(&site, &account, e, &http_host, format.unwrap_or("html"));
            if access_denied && r.status().is_redirection() {
                cacheable_redirect(&site, &main.cache, r).await
            } else {
                r
            }
        }
    }
}

/// A redirect of `AccessDeniedSubscriber` or `CsrfExceptionSubscriber` as
/// PHP sends it: `RedirectResponseSubscriber` makes it a
/// `LocalRedirectResponse` (`CacheableResponseInterface`, no tags), the
/// dynamic page cache did not see the request (`UNCACHEABLE (302)`), and
/// `FinishResponseSubscriber` sets the cache headers; the page cache stores
/// it for anonymous requests.
async fn cacheable_redirect(
    site: &HttpSite,
    cache: &crate::page_cache::CacheRequest,
    mut r: Response,
) -> Response {
    let status = r.status().as_u16();
    let policy =
        rupal_page_cache::policy::page_cache_response_policy(&rupal_page_cache::ResponseFacts {
            status,
            route_no_cache: false,
            route_admin: false,
            kill_switch: cache.kill_switch.is_triggered(),
        });
    let cacheable = cache.page_cache_policy("GET") == Some(rupal_page_cache::Policy::Allow)
        && policy != Some(rupal_page_cache::Policy::Deny);
    let max_age = crate::page_cache::site_page_max_age(site).await;
    let request_time = rupal_kernel::RequestContext::with(|c| c.time.request_time())
        .unwrap_or_else(|| site.clock.now());
    let h = r.headers_mut();
    crate::page::finish_headers(h);
    for (name, value) in
        rupal_page_cache::page_cache::finish_cache_headers(cacheable, max_age, request_time, false)
    {
        if let Ok(v) = HeaderValue::from_str(&value) {
            h.insert(name, v);
        }
    }
    if let Ok(v) =
        HeaderValue::from_str(&rupal_page_cache::dynamic::sub_request_header(status, None))
    {
        h.insert("x-drupal-dynamic-cache", v);
    }
    r.extensions_mut()
        .insert(crate::page_cache::ResponseCacheability {
            tags: Vec::new(),
            policy,
        });
    r
}

/// A full HTML page, or 501 with the marker when a part is not ported.
async fn page_response(
    site: &HttpSite,
    account: &UserSession,
    main: crate::page::MainRequest<'_>,
    content_route: &str,
    status: StatusCode,
    marker_route: &str,
    request: Arc<rupal_page::ControllerRequest>,
) -> Response {
    let permissions = match load_permissions(site, account).await {
        Ok(p) => p,
        Err(e) => return internal_error(&e),
    };
    let fallback = main.clone();
    let method_cacheable = matches!(request.method.as_str(), "GET" | "HEAD");
    let result = match crate::page::html_page(
        site,
        account,
        &permissions,
        main,
        content_route,
        status,
        Arc::clone(&request),
    )
    .await
    {
        // A controller threw AccessDeniedHttpException: the system.403
        // sub-request (ExceptionHtmlSubscriber), with the main route.
        Err(rupal_page::PageError::AccessDenied) if content_route != "system.403" => {
            let main = crate::page::MainRequest {
                raw: rupal_php_compat::PhpArray::new(),
                raw_parameters: Vec::new(),
                ..fallback
            };
            crate::page::html_page(
                site,
                account,
                &permissions,
                main,
                "system.403",
                StatusCode::FORBIDDEN,
                request,
            )
            .await
            .map(|r| controller_exception_response(site, method_cacheable, r))
        }
        // A controller threw NotFoundHttpException: the system.404
        // sub-request, unless Fast404 answers (the
        // dynamic page cache stores its response: MISS).
        Err(rupal_page::PageError::NotFound) if content_route != "system.404" => {
            if let Some(r) = fast_404(site, &fallback, "MISS").await {
                return r;
            }
            let main = crate::page::MainRequest {
                raw: rupal_php_compat::PhpArray::new(),
                raw_parameters: Vec::new(),
                ..fallback
            };
            crate::page::html_page(
                site,
                account,
                &permissions,
                main,
                "system.404",
                StatusCode::NOT_FOUND,
                request,
            )
            .await
            .map(|r| controller_exception_response(site, method_cacheable, r))
        }
        other => other,
    };
    match result {
        Ok(r) => r,
        Err(e) => match e.not_implemented() {
            Some(reason) => not_implemented(marker_route, &format!("page: {reason}")),
            None => internal_error(&e.to_string()),
        },
    }
}

/// `Fast404ExceptionHtmlSubscriber::on404()` (priority 200, before the
/// themed 404 page): when `system.performance`
/// `fast_404.enabled` is set, the path info does not match
/// `fast_404.exclude_paths` and matches `fast_404.paths` (`.txt`, `.png`,
/// ... by default), the answer is the short `fast_404.html` with `@path` =
/// the escaped request URI, cache context `url`, tag `4xx-response`.
async fn fast_404(
    site: &HttpSite,
    main: &crate::page::MainRequest<'_>,
    dynamic_header: &'static str,
) -> Option<Response> {
    let storage = rupal_config::DatabaseStorage::cached(&site.conn);
    let config = storage.read("", "system.performance").await.ok()??;
    let fast = config.get("fast_404")?;
    let text = |k: &str| fast.get(k).map(access::php_text).unwrap_or_default();
    let enabled = fast
        .get("enabled")
        .is_some_and(|v| !rupal_render::markup::php_empty(v));
    let exclude = text("exclude_paths");
    let paths = text("paths");
    let path_info = &main.path_info;
    if !enabled
        || exclude.is_empty()
        || rupal_typed_data::php::preg_match(&exclude, path_info) != Some(false)
        || paths.is_empty()
        || rupal_typed_data::php::preg_match(&paths, path_info) != Some(true)
    {
        return None;
    }
    let uri = if main.query_string.is_empty() {
        format!("http://{}{path_info}", main.http_host)
    } else {
        format!("http://{}{path_info}?{}", main.http_host, main.query_string)
    };
    let body = text("html").replace("@path", &rupal_component::html::escape(&uri));
    let mut r = (StatusCode::NOT_FOUND, body).into_response();
    r.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/html; charset=utf-8"),
    );
    let mut r = cacheable_redirect(site, &main.cache, r).await;
    let mut tags = vec!["4xx-response".to_owned(), "http_response".to_owned()];
    if site.module_enabled("user") {
        tags.push("config:user.role.anonymous".to_owned());
    }
    if let Some(c) = r
        .extensions_mut()
        .get_mut::<crate::page_cache::ResponseCacheability>()
    {
        c.tags = rupal_cache::merge_tags([tags.as_slice()]);
    }
    if site.module_enabled("dynamic_page_cache") {
        r.headers_mut().insert(
            rupal_page_cache::dynamic::HEADER,
            HeaderValue::from_static(dynamic_header),
        );
    }
    Some(r)
}

/// The exception page of an exception that a controller threw. Unlike an access check's `CacheableAccessDeniedHttpException`,
/// the plain `AccessDeniedHttpException`/`NotFoundHttpException` is no
/// cacheable dependency: `makeSubrequest()` adds it and the response gets
/// max-age 0. The main request passed routing, so the dynamic page cache's
/// request subscriber ran for it and its response subscriber answers
/// `UNCACHEABLE (poor cacheability)` (not the sub-request form), unless the
/// sub-request was a HIT: then the header stays `HIT`
/// (`rupal_page_cache::dynamic::controller_exception_header()`).
fn controller_exception_response(
    site: &HttpSite,
    method_cacheable: bool,
    mut r: Response,
) -> Response {
    if site.module_enabled("dynamic_page_cache") && method_cacheable {
        let sub_request = r
            .headers()
            .get(rupal_page_cache::dynamic::HEADER)
            .and_then(|v| v.to_str().ok());
        let value = rupal_page_cache::dynamic::controller_exception_header(sub_request);
        r.headers_mut().insert(
            rupal_page_cache::dynamic::HEADER,
            HeaderValue::from_static(value),
        );
    }
    r
}

/// The file part that `PathProcessorImageStyles` stripped from the path
/// (`/…/styles/<style>/<scheme>/<file>` processed to
/// `/…/styles/<style>/<scheme>`), decoded like the path.
fn image_style_file(path: &[u8], processed: &[u8]) -> Option<String> {
    if !processed.windows(8).any(|w| w == b"/styles/") {
        return None;
    }
    let decoded = rupal_routing::url_decode(path, true);
    let rest = decoded.strip_prefix(processed)?.strip_prefix(b"/")?;
    (!rest.is_empty()).then(|| String::from_utf8_lossy(rest).into_owned())
}

/// The path that `PathProcessorFiles` stripped (`/system/files/<file>`
/// processed to `/system/files`), decoded like the path.
fn system_files_file(path: &[u8], processed: &[u8]) -> Option<String> {
    if processed != b"/system/files" {
        return None;
    }
    let decoded = rupal_routing::url_decode(path, true);
    let rest = decoded.strip_prefix(crate::routes::SYSTEM_FILES_PREFIX)?;
    (!rest.is_empty()).then(|| String::from_utf8_lossy(rest).into_owned())
}

/// The query string as ordered pairs (first value of a name wins).
pub(crate) fn parse_query_pairs(q: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for pair in q.split('&').filter(|p| !p.is_empty()) {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        let k =
            String::from_utf8_lossy(&rupal_routing::url_decode(k.as_bytes(), true)).into_owned();
        let v =
            String::from_utf8_lossy(&rupal_routing::url_decode(v.as_bytes(), true)).into_owned();
        // parse_str(): `a[]=1&a[]=2` keeps both (an array); a repeated
        // plain key keeps its first position and the last value.
        if k.contains('[') {
            out.push((k, v));
        } else if let Some(existing) = out.iter_mut().find(|(x, _)| *x == k) {
            existing.1 = v;
        } else {
            out.push((k, v));
        }
    }
    out
}

/// `RouterListener` with `AccessAwareRouter`: match, convert parameters,
/// check access. Returns the route name and the raw route parameters.
#[allow(clippy::too_many_arguments)]
async fn route_and_access(
    site: &HttpSite,
    session: &Session,
    account: &UserSession,
    content_langcode: &str,
    processed: &[u8],
    request: &MatchRequest<'_>,
    query: &std::collections::HashMap<String, String>,
    raw_query: &str,
    log: &crate::exception_log::LogRequest,
) -> Result<(String, rupal_php_compat::PhpArray), KernelException> {
    let router = site.routes.router();
    let matched = router
        .match_processed(processed, request)
        .map_err(|e| match e {
            MatchError::NoRoutes => KernelException::NotFound(NotFound::NoRoutes),
            MatchError::NotFound => KernelException::NotFound(NotFound::NoMatch),
            MatchError::MethodNotAllowed(m) => KernelException::MethodNotAllowed(m),
            MatchError::UnsupportedMediaType => KernelException::UnsupportedMediaType,
            MatchError::NotAcceptable(formats) => KernelException::NotAcceptable(formats),
        })?;
    let name = matched.route_name.as_str().to_owned();
    let entry = router
        .provider()
        .route_by_name(&name)
        .ok_or_else(|| KernelException::Internal(format!("route {name} vanished")))?;
    let route = &entry.route;

    // Route enhancers: ParamConversionEnhancer.
    match params::convert(&site.conn, route, &matched.raw_parameters).await {
        Ok(()) => {}
        Err(ParamError::NotFound(parameter)) => {
            // ParamConversionEnhancer: ParamNotConvertedException.
            return Err(KernelException::NotFound(NotFound::ParamNotConverted(
                format!(
                    "The \"{parameter}\" parameter was not converted for the path \"{}\" (route name: \"{name}\")",
                    route.path()
                ),
            )));
        }
        Err(ParamError::NotImplemented(kind)) => {
            return Err(KernelException::NotImplemented(
                name,
                format!("param: {kind}"),
            ));
        }
    }

    // AccessAwareRouter: AccessManager::checkRequest().
    let permissions = load_permissions(site, account)
        .await
        .map_err(KernelException::Internal)?;
    let csrf_valid = match route.requirement("_csrf_token") {
        Some(_) => {
            let token = query.get("token").map_or("", String::as_str);
            let value = access::csrf_path(route, &matched.raw_parameters);
            Some(
                site.csrf
                    .validate(session, token, &value)
                    .await
                    .map_err(|e| KernelException::Internal(e.to_string()))?,
            )
        }
        None => None,
    };
    let system_cron = match route.requirement("_access_system_cron") {
        Some(_) => Some(crate::cron::access(site, &matched.raw_parameters, log).await),
        None => None,
    };
    let user_register = match route.requirement("_access_user_register") {
        Some(_) => Some(
            config_value(site, "user.settings", &["register"])
                .await
                .unwrap_or_default(),
        ),
        None => None,
    };
    let entity_access = match route.requirement("_entity_access") {
        Some(spec) => entity_access(site, spec, &matched.raw_parameters, account, &permissions)
            .await
            .map_err(KernelException::Internal)?,
        None => match route.requirement("_entity_delete_multiple_access") {
            Some(entity_type) => entity_delete_multiple_access(site, entity_type, account)
                .await
                .map_err(KernelException::Internal)?,
            None => None,
        },
    };
    let entity_create_access = match route
        .requirement("_entity_create_access")
        .or_else(|| route.requirement("_entity_create_any_access"))
    {
        Some(spec) => entity_create_access(site, spec, &matched.raw_parameters, account)
            .await
            .map_err(KernelException::Internal)?,
        None => None,
    };
    let block_content_reusable = match route.requirement("_block_content_reusable") {
        Some(_) => block_content_reusable(site, &matched.raw_parameters)
            .await
            .map_err(KernelException::Internal)?,
        None => None,
    };
    let content_moderation_latest_version =
        match route.requirement("_content_moderation_latest_version") {
            Some(_) => {
                let entity_type = route
                    .requirement("_entity_access")
                    .and_then(|spec| spec.split_once('.'))
                    .map_or("", |(t, _)| t);
                content_entity_access(
                    site,
                    entity_type,
                    access::LATEST_VERSION,
                    &matched.raw_parameters,
                    account,
                )
                .await
                .map_err(KernelException::Internal)?
            }
            None => None,
        };
    // WorkflowStateTransitionOperationsAccessCheck: `add-<type>` is
    // the workflow's access for the operation, `update-<type>` and
    // `delete-<type>` with the state or transition ID of the path.
    let workflow_access = match route.requirement("_workflow_access") {
        Some(op) => {
            let ty = op.split_once('-').map_or("", |(_, t)| t);
            let id = matched
                .raw_parameters
                .get(format!("workflow_{ty}").as_str())
                .map(access::php_text);
            let operation = if op.starts_with("add-") {
                Some(op.to_owned())
            } else {
                id.map(|id| format!("{op}:{id}"))
            };
            match operation {
                Some(operation) => config_entity_access(
                    site,
                    "workflow",
                    &operation,
                    &matched.raw_parameters,
                    &permissions,
                )
                .await
                .map_err(KernelException::Internal)?,
                None => Some(access::AccessResult::Neutral),
            }
        }
        None => None,
    };
    let custom = match route.requirement("_custom_access") {
        Some(c) if access::custom_access_callables(c) => crate::menu::custom_access(&site.conn)
            .await
            .map_err(KernelException::Internal)?,
        Some(c) if c.trim_start_matches('\\') == COMMENT_REPLY_ACCESS => {
            match comment_reply_access(site, &matched.raw_parameters, account, &permissions)
                .await
                .map_err(KernelException::Internal)?
            {
                Some(r) => vec![(COMMENT_REPLY_ACCESS.to_owned(), r)],
                None => Vec::new(),
            }
        }
        Some(c) if c.trim_start_matches('\\') == crate::workspaces::ACTIVATE_ACCESS => {
            vec![(
                crate::workspaces::ACTIVATE_ACCESS.to_owned(),
                crate::workspaces::activate_access(&matched.raw_parameters),
            )]
        }
        // The `_custom_access` callables of the module crates
        // (rupal_page::custom_access).
        Some(c) => {
            match rupal_page::custom_access::find(c).filter(|k| site.module_enabled(k.module)) {
                Some(check) => {
                    let query = rupal_component::php::parse_str(raw_query.as_bytes());
                    let has_permission = |p: &str| permissions.has(p);
                    let permissions_ref = &permissions;
                    let entity = move |entity_type: String, operation: String, id: String| {
                        let fut: std::pin::Pin<
                            Box<
                                dyn std::future::Future<
                                        Output = Result<
                                            Option<rupal_page::custom_access::CustomAccess>,
                                            String,
                                        >,
                                    > + Send
                                    + '_,
                            >,
                        > = Box::pin(async move {
                            let r = if operation == "create" {
                                let mut raw = rupal_php_compat::PhpArray::new();
                                raw.insert(
                                    format!("{entity_type}_type").as_str(),
                                    rupal_php_compat::Value::str(&id),
                                );
                                self::entity_create_access(
                                    site,
                                    &format!("{entity_type}:{{{entity_type}_type}}"),
                                    &raw,
                                    account,
                                )
                                .await?
                            } else {
                                let mut raw = rupal_php_compat::PhpArray::new();
                                raw.insert(entity_type.as_str(), rupal_php_compat::Value::str(&id));
                                self::entity_access(
                                    site,
                                    &format!("{entity_type}.{operation}"),
                                    &raw,
                                    account,
                                    permissions_ref,
                                )
                                .await?
                            };
                            Ok(r.map(|k| match k {
                                access::AccessResult::Allowed => {
                                    rupal_page::custom_access::CustomAccess::Allowed
                                }
                                access::AccessResult::Neutral => {
                                    rupal_page::custom_access::CustomAccess::Neutral
                                }
                                access::AccessResult::Forbidden => {
                                    rupal_page::custom_access::CustomAccess::Forbidden
                                }
                            }))
                        });
                        fut
                    };
                    let modules: Vec<String> = site.enabled.clone();
                    let args = rupal_page::custom_access::CustomAccessArgs {
                        conn: &site.conn,
                        hash_salt: &site.settings.hash_salt,
                        query: &query,
                        has_permission: &has_permission,
                        entity_access: &entity,
                        modules: &modules,
                        raw_parameters: &matched.raw_parameters,
                    };
                    match (check.check)(&args).await {
                        Ok(r) => vec![(
                            c.to_owned(),
                            match r {
                                rupal_page::custom_access::CustomAccess::Allowed => {
                                    access::AccessResult::Allowed
                                }
                                rupal_page::custom_access::CustomAccess::Neutral => {
                                    access::AccessResult::Neutral
                                }
                                rupal_page::custom_access::CustomAccess::Forbidden => {
                                    access::AccessResult::Forbidden
                                }
                            },
                        )],
                        Err(e) => return Err(KernelException::Internal(e)),
                    }
                }
                None => Vec::new(),
            }
        }
        None => Vec::new(),
    };
    let theme_access = route.requirement("_access_theme").map(|_| {
        let theme = matched
            .raw_parameters
            .get("theme")
            .map(access::php_text)
            .unwrap_or_default();
        access::AccessResult::allowed_if(
            site.menu
                .as_ref()
                .is_some_and(|m| m.ui_themes.contains(&theme)),
        )
    });
    let display_mode_enabled = match access::display_mode_parameter(route) {
        Some(_) => {
            let enabled = enabled_displays(site)
                .await
                .map_err(KernelException::Internal)?;
            access::display_mode_enabled(route, &matched.raw_parameters, &enabled)
        }
        None => None,
    };
    // LayoutBuilderAccessCheck of the `overrides` and `defaults` storages
    // of nodes.
    let layout_builder_access = match route.requirement("_layout_builder_access") {
        Some(_) if site.module_enabled("layout_builder") => {
            crate::page::layout_builder_access(site, &permissions, route, &matched.raw_parameters)
                .await
        }
        _ => None,
    };
    let content_translation_access = crate::content_translation::access(
        site,
        route,
        &matched.raw_parameters,
        account,
        &permissions,
        content_langcode,
    )
    .await;
    let field_reuse_access = match route.requirement("_field_ui_field_reuse_access") {
        Some(_) => {
            let storages = reusable_field_storages(site)
                .await
                .map_err(KernelException::Internal)?;
            access::field_reuse_access(route, &matched.raw_parameters, &storages, &permissions)
        }
        None => None,
    };
    let input = |admin_block_access| AccessInput {
        field_reuse_access,
        content_translation_access,
        theme_access,
        display_mode_enabled,
        layout_builder_access,
        account,
        permissions: &permissions,
        csrf_valid,
        user_register: user_register.clone(),
        system_cron,
        update_free_access: site.settings.update_free_access,
        entity_access,
        entity_create_access,
        block_content_reusable,
        admin_block_access,
        custom_access: &custom,
        content_moderation_latest_version,
        workflow_access,
    };
    // SystemAdminMenuBlockAccessCheck reads the menu tree: only when the
    // other checks do not decide already (andIf()).
    let mut result = access::check_route(route, &input(None));
    if let RouteAccess::NotImplemented(keys) = &result
        && keys
            .iter()
            .all(|k| rupal_menu::tree::ADMIN_BLOCK_REQUIREMENTS.contains(&k.as_str()))
    {
        let rows = rupal_menu::links::load_rows(&site.conn)
            .await
            .map_err(|e| KernelException::NotImplemented(name.clone(), format!("access: {e}")))?;
        let storage = crate::workspaces::menu_tree_storage(site, rows)
            .await
            .map_err(|e| KernelException::NotImplemented(name.clone(), format!("access: {e}")))?;
        let checker = crate::menu::MenuAccess::new(
            std::sync::Arc::new(router.provider().clone()),
            account,
            &permissions,
            std::sync::Arc::new(storage),
            custom.clone(),
        )
        .with_ui_themes(
            site.menu
                .as_ref()
                .map(|m| std::sync::Arc::clone(&m.ui_themes))
                .unwrap_or_default(),
        );
        let allowed = match checker.admin_block(&name, &matched.raw_parameters) {
            Ok(b) => b,
            Err(rupal_menu::MenuError::NotImplemented(reason)) => {
                return Err(KernelException::NotImplemented(
                    name,
                    format!("access: {reason}"),
                ));
            }
            Err(e) => return Err(KernelException::Internal(e.to_string())),
        };
        result = access::check_route(route, &input(Some(allowed)));
    }
    match result {
        RouteAccess::Allowed => Ok((name, matched.raw_parameters.clone())),
        RouteAccess::Denied => {
            let reason = access::denied_reason(route, &input(None), query.contains_key("token"));
            Err(KernelException::AccessDenied(name, reason))
        }
        RouteAccess::NotImplemented(keys) => Err(KernelException::NotImplemented(
            name,
            format!("access: {}", keys.join(", ")),
        )),
    }
}

/// The permissions of the account (`rupal_access::AccessPolicyProcessor`:
/// `user.role.<rid>` config, `is_admin` roles; uid 1 has all with
/// `security.enable_super_user`, default TRUE).
/// `AccountInterface::hasPermission()` of the request's account.
pub(crate) async fn account_has_permission(
    site: &HttpSite,
    account: &UserSession,
    permission: &str,
) -> bool {
    load_permissions(site, account)
        .await
        .is_ok_and(|p| p.is_admin || p.names.iter().any(|n| n == permission))
}

/// The permissions of the request's account.
pub(crate) async fn account_permissions(
    site: &HttpSite,
    account: &UserSession,
) -> Result<Permissions, String> {
    load_permissions(site, account).await
}

async fn load_permissions(site: &HttpSite, account: &UserSession) -> Result<Permissions, String> {
    // Calculated once per request (`rupal_access::PermissionsMemo`).
    let calculated = rupal_access::AccessPolicyProcessor::default()
        .calculate(&site.conn, account)
        .await
        .map_err(|e| e.to_string())?;
    Ok(calculated.item.unwrap_or_default())
}

/// `EntityAccessCheck` (`_entity_access: <type>.<operation>`): only user
/// entities so far, and only while no module with entity access hooks is
/// enabled. `None`: not implemented.
/// The session of a temp store read by an access check: authenticated
/// owners are the user ID, so no session value is read or written.
struct NoTempStoreSession;

impl rupal_keyvalue::TempStoreSession for NoTempStoreSession {
    fn get(&self, _key: &str) -> Option<String> {
        None
    }
    fn set(&self, _key: &str, _value: String) {}
}

/// `EntityDeleteMultipleAccessCheck::access()` (`_entity_delete_multiple_access`,
/// reported through the `_entity_access` input): the user's selection in the
/// private tempstore `entity_delete_multiple_confirm` (`<uid>:<type>`),
/// neutral without one; allowed when one entity of it may be deleted, else
/// forbidden. Ported for nodes and comments; for the other entity types only the empty
/// selection (neutral: the 403 of `/admin/content/comment/delete` opened
/// without a selection).
async fn entity_delete_multiple_access(
    site: &HttpSite,
    entity_type: &str,
    account: &UserSession,
) -> Result<Option<access::AccessResult>, String> {
    // In a workspace, delete access needs workspaces' isEntityDeletable()
    // (not ported).
    if rupal_entity::workspaces::active().is_some() {
        return Ok(None);
    }
    let factory = rupal_keyvalue::TempStoreFactory::new(
        Arc::new(rupal_keyvalue::DatabaseExpirableFactory::new(
            Arc::clone(&site.conn),
            Arc::clone(&site.time),
        )),
        Arc::new(rupal_keyvalue::DatabaseLockBackend::new(
            Arc::clone(&site.conn),
            Arc::clone(&site.time),
        )),
        Arc::clone(&site.time),
        None,
    );
    let store = factory.private(
        "entity_delete_multiple_confirm",
        rupal_keyvalue::CurrentUser { uid: account.uid },
        Arc::new(NoTempStoreSession),
    );
    let selection = store
        .get(&format!("{}:{entity_type}", account.uid))
        .await
        .map_err(|e| e.to_string())?;
    let Some(serde_json::Value::Object(selection)) = selection else {
        return Ok(Some(access::AccessResult::Neutral));
    };
    if selection.is_empty() {
        return Ok(Some(access::AccessResult::Neutral));
    }
    let comment = entity_type == "comment" && site.module_enabled("comment");
    if entity_type != "node" && !comment {
        return Ok(None);
    }
    for id in selection.keys() {
        let mut raw = rupal_php_compat::PhpArray::new();
        raw.insert(entity_type, rupal_php_compat::Value::str(id));
        let result = if comment {
            // CommentAccessControlHandler.
            content_entity_access(site, "comment", "delete", &raw, account).await?
        } else {
            node_access(site, "delete", &raw, account).await?
        };
        if result == Some(access::AccessResult::Allowed) {
            return Ok(Some(access::AccessResult::Allowed));
        }
    }
    Ok(Some(access::AccessResult::Forbidden))
}

async fn entity_access(
    site: &HttpSite,
    spec: &str,
    raw: &rupal_php_compat::PhpArray,
    account: &UserSession,
    permissions: &Permissions,
) -> Result<Option<access::AccessResult>, String> {
    let Some((entity_type, operation)) = spec.split_once('.') else {
        return Ok(None);
    };
    // Config entities of the Field UI and node type forms.
    if let Some(r) = config_entity_access(site, entity_type, operation, raw, permissions).await? {
        return Ok(Some(r));
    }
    // WorkspaceAccessControlHandler.
    if entity_type == "workspace" {
        return crate::workspaces::workspace_access(site, operation, raw, account, permissions)
            .await;
    }
    // workspaces' EntityAccess::entityAccess(), or'ed with the handler.
    let hook = if site.module_enabled("workspaces") {
        match crate::workspaces::entity_access_hook(entity_type, operation, account, permissions) {
            Some(r) => r,
            None => return Ok(None),
        }
    } else {
        access::AccessResult::Neutral
    };
    Ok(
        entity_access_handler(site, entity_type, operation, raw, account, permissions)
            .await?
            .map(|r| r.or_if(hook)),
    )
}

/// The access control handlers of [`entity_access`].
async fn entity_access_handler(
    site: &HttpSite,
    entity_type: &str,
    operation: &str,
    raw: &rupal_php_compat::PhpArray,
    account: &UserSession,
    permissions: &Permissions,
) -> Result<Option<access::AccessResult>, String> {
    if entity_type == "node" {
        return node_access(site, operation, raw, account).await;
    }
    // `<type>_revision.<operation>`: the revision of the
    // `entity_revision:<type>` parameter (EntityRevisionParamConverter).
    if let Some(revisioned) = entity_type.strip_suffix("_revision")
        && matches!(
            revisioned,
            "node" | "taxonomy_term" | "block_content" | "media"
        )
    {
        return content_revision_access(site, revisioned, operation, raw, account).await;
    }
    if entity_type == "block_content" {
        return content_entity_access(site, "block_content", operation, raw, account).await;
    }
    // TermAccessControlHandler (rupal-entity; modules/taxonomy).
    if entity_type == "taxonomy_term" {
        return content_entity_access(site, entity_type, operation, raw, account).await;
    }
    // CommentAccessControlHandler (rupal-entity; modules/comment).
    if entity_type == "comment" && site.module_enabled("comment") {
        return content_entity_access(site, entity_type, operation, raw, account).await;
    }
    // MediaAccessControlHandler (rupal-entity; modules/media).
    if entity_type == "media" && site.module_enabled("media") {
        return content_entity_access(site, entity_type, operation, raw, account).await;
    }
    if matches!(
        entity_type,
        "block" | "menu" | "menu_link_content" | "view" | "path_alias" | "media_type"
    ) {
        let locked = match (entity_type, raw.get("menu")) {
            ("menu", Some(id)) => {
                let name = format!("system.menu.{}", access::php_text(id));
                rupal_config::DatabaseStorage::new(&site.conn)
                    .read("", &name)
                    .await
                    .map_err(|e| e.to_string())?
                    .and_then(|v| v.get("locked").cloned())
                    .is_some_and(|v| !rupal_render::markup::php_empty(&v))
            }
            _ => false,
        };
        return Ok(access::admin_permission_entity_access(
            entity_type,
            operation,
            locked,
            permissions,
        ));
    }
    // FileAccessControlHandler::checkAccess() for `delete`: `delete any file`, or `delete own files` for the
    // owner.
    if entity_type == "file" && operation == "delete" {
        if permissions.has("delete any file") {
            return Ok(Some(access::AccessResult::Allowed));
        }
        if !permissions.has("delete own files") {
            return Ok(Some(access::AccessResult::Neutral));
        }
        let fid = raw
            .get("file")
            .map(access::php_text)
            .and_then(|v| v.parse::<i64>().ok())
            .unwrap_or(0);
        let owner = site
            .conn
            .fetch_field(
                "SELECT [uid] FROM {file_managed} WHERE [fid] = :fid",
                &rupal_database::args![":fid" => fid],
            )
            .await
            .map_err(|e| e.to_string())?
            .and_then(|v| v.as_i64());
        return Ok(Some(access::AccessResult::allowed_if(
            owner == i64::try_from(account.uid).ok(),
        )));
    }
    if entity_type != "user" {
        return Ok(None);
    }
    let Some(uid) = raw
        .get("user")
        .map(access::php_text)
        .and_then(|v| v.parse::<u64>().ok())
    else {
        return Ok(None);
    };
    let status = site
        .conn
        .fetch_field(
            "SELECT [status] FROM {users_field_data} WHERE [uid] = :uid AND [default_langcode] = 1",
            &rupal_database::args![":uid" => i64::try_from(uid).unwrap_or(i64::MAX)],
        )
        .await
        .map_err(|e| e.to_string())?;
    let active = status.and_then(|v| v.as_i64()) == Some(1);
    Ok(access::user_entity_access(
        operation,
        access::UserEntity { uid, active },
        account,
        permissions,
    ))
}

/// Access of the config entities that the node type and Field UI forms
/// edit: `NodeTypeAccessControlHandler` (`delete`: forbidden for a locked
/// type, else `administer content types`) and
/// `FieldConfigAccessControlHandler` (`delete` of a locked storage is
/// forbidden; else `administer <entity type> fields`). `None`: another type.
async fn config_entity_access(
    site: &HttpSite,
    entity_type: &str,
    operation: &str,
    raw: &rupal_php_compat::PhpArray,
    permissions: &Permissions,
) -> Result<Option<access::AccessResult>, String> {
    let storage = rupal_config::DatabaseStorage::cached(&site.conn);
    let read = |name: String| {
        let storage = &storage;
        async move {
            match storage.read("", &name).await.map_err(|e| e.to_string())? {
                Some(rupal_php_compat::Value::Array(a)) => Ok::<_, String>(Some(a)),
                _ => Ok(None),
            }
        }
    };
    let locked = |a: &rupal_php_compat::PhpArray, key: &str| {
        matches!(
            a.get(key),
            Some(rupal_php_compat::Value::Bool(true) | rupal_php_compat::Value::Int(1))
        )
    };
    match entity_type {
        // EditorAccessControlHandler: the format's access
        // (FilterFormatAccessControlHandler `use`: the fallback format, or
        // `use text format <format>`).
        "editor" if operation == "use" => {
            let Some(id) = raw.get("editor").map(access::php_text) else {
                return Ok(None);
            };
            let Some(editor) = read(format!("editor.editor.{id}")).await? else {
                return Ok(None);
            };
            let format = editor
                .get("format")
                .map(access::php_text)
                .unwrap_or_default();
            let fallback = read("filter.settings".into())
                .await?
                .and_then(|s| s.get("fallback_format").map(access::php_text))
                .unwrap_or_default();
            Ok(Some(access::AccessResult::allowed_if(
                format == fallback || permissions.has(&format!("use text format {format}")),
            )))
        }
        "node_type" => {
            let Some(id) = raw.get("node_type").map(access::php_text) else {
                return Ok(None);
            };
            let Some(t) = read(format!("node.type.{id}")).await? else {
                return Ok(None);
            };
            if operation == "delete" && locked(&t, "locked") {
                return Ok(Some(access::AccessResult::Forbidden));
            }
            Ok(Some(access::AccessResult::allowed_if(
                permissions.has("administer content types"),
            )))
        }
        "field_config" => {
            let Some(id) = raw.get("field_config").map(access::php_text) else {
                return Ok(None);
            };
            let Some(field) = read(format!("field.field.{id}")).await? else {
                return Ok(None);
            };
            let target = field
                .get("entity_type")
                .and_then(rupal_php_compat::Value::as_str)
                .unwrap_or_default()
                .to_owned();
            let field_name = field
                .get("field_name")
                .and_then(rupal_php_compat::Value::as_str)
                .unwrap_or_default()
                .to_owned();
            if operation == "delete"
                && let Some(s) = read(format!("field.storage.{target}.{field_name}")).await?
                && locked(&s, "locked")
            {
                return Ok(Some(access::AccessResult::Forbidden));
            }
            Ok(Some(access::AccessResult::allowed_if(
                permissions.has(&format!("administer {target} fields")),
            )))
        }
        // BlockTypeAccessControlHandler: `view` with `access block library`,
        // else the admin permission (`administer block types`).
        "block_content_type" => {
            let Some(id) = raw.get("block_content_type").map(access::php_text) else {
                return Ok(None);
            };
            if read(format!("block_content.type.{id}")).await?.is_none() {
                return Ok(None);
            }
            Ok(Some(access::AccessResult::allowed_if(
                permissions.has("administer block types")
                    || (operation == "view" && permissions.has("access block library")),
            )))
        }
        // LanguageAccessControlHandler: locked
        // languages cannot be changed, the default language cannot be
        // deleted; else the admin permission.
        "configurable_language" => {
            let Some(id) = raw.get("configurable_language").map(access::php_text) else {
                return Ok(None);
            };
            let Some(l) = read(format!("language.entity.{id}")).await? else {
                return Ok(None);
            };
            if matches!(operation, "update" | "delete") && locked(&l, "locked") {
                return Ok(Some(access::AccessResult::Forbidden));
            }
            if operation == "delete" {
                let default = read("system.site".into())
                    .await?
                    .and_then(|s| s.get("default_langcode").map(access::php_text))
                    .unwrap_or_else(|| "en".into());
                if default == id {
                    return Ok(Some(access::AccessResult::Forbidden));
                }
            }
            Ok(Some(access::AccessResult::allowed_if(
                permissions.has("administer languages"),
            )))
        }
        // WorkflowAccessControlHandler (modules/workflows) with
        // content_moderation's hook_entity_access(): `administer workflows`;
        // `delete-state:<id>` also needs more than one state and a state
        // that the workflow type does not require (content_moderation:
        // draft, published), and is forbidden for the default moderation
        // state.
        "workflow" => {
            let Some(id) = raw.get("workflow").map(access::php_text) else {
                return Ok(None);
            };
            let Some(w) = read(format!("workflows.workflow.{id}")).await? else {
                return Ok(None);
            };
            let admin = permissions.has("administer workflows");
            let Some(state) = operation.strip_prefix("delete-state:") else {
                return Ok(Some(access::AccessResult::allowed_if(admin)));
            };
            let settings = w.get("type_settings");
            let moderated = w.get("type").and_then(rupal_php_compat::Value::as_str)
                == Some("content_moderation");
            let default_state = settings
                .and_then(|s| s.get("default_moderation_state"))
                .map(access::php_text)
                .unwrap_or_default();
            if moderated && !default_state.is_empty() && default_state == state {
                return Ok(Some(access::AccessResult::Forbidden));
            }
            let states = settings
                .and_then(|s| s.get("states"))
                .and_then(rupal_php_compat::Value::as_array)
                .map_or(0, rupal_php_compat::PhpArray::len);
            let required = moderated && matches!(state, "draft" | "published");
            Ok(Some(access::AccessResult::allowed_if(
                states > 1 && admin && !required,
            )))
        }
        // VocabularyAccessControlHandler (modules/taxonomy): `access
        // taxonomy overview` and `view` with the overview permission or
        // `administer taxonomy`; `reset all weights` and the rest with
        // `administer taxonomy`.
        "taxonomy_vocabulary" => {
            let Some(id) = raw.get("taxonomy_vocabulary").map(access::php_text) else {
                return Ok(None);
            };
            if read(format!("taxonomy.vocabulary.{id}")).await?.is_none() {
                return Ok(None);
            }
            let admin = permissions.has("administer taxonomy");
            Ok(Some(access::AccessResult::allowed_if(match operation {
                "access taxonomy overview" | "view" => {
                    admin || permissions.has("access taxonomy overview")
                }
                _ => admin,
            })))
        }
        // The config entity types of the admin list pages:
        // `EntityAccessControlHandler::checkAccess()` with the admin
        // permission; DateFormatAccessControlHandler (a locked format cannot
        // be updated or deleted), RoleAccessControlHandler (the anonymous and
        // authenticated roles cannot be deleted), FilterFormatAccessControlHandler
        // (the fallback format cannot be disabled; `use` is not a route
        // operation), ImageStyle and ResponsiveImageStyle (admin permission).
        "date_format"
        | "user_role"
        | "filter_format"
        | "image_style"
        | "responsive_image_style"
        | "comment_type"
        | "entity_view_mode"
        | "entity_form_mode" => {
            let (prefix, permission) = match entity_type {
                "date_format" => ("core.date_format.", "administer site configuration"),
                "user_role" => ("user.role.", "administer permissions"),
                "filter_format" => ("filter.format.", "administer filters"),
                "image_style" => ("image.style.", "administer image styles"),
                "comment_type" => ("comment.type.", "administer comment types"),
                "entity_view_mode" => ("core.entity_view_mode.", "administer display modes"),
                "entity_form_mode" => ("core.entity_form_mode.", "administer display modes"),
                _ => ("responsive_image.styles.", "administer responsive images"),
            };
            let Some(id) = raw.get(entity_type).map(access::php_text) else {
                return Ok(None);
            };
            let Some(entity) = read(format!("{prefix}{id}")).await? else {
                return Ok(None);
            };
            let forbidden = match (entity_type, operation) {
                ("date_format", "update" | "delete") => locked(&entity, "locked"),
                ("user_role", "delete") => matches!(id.as_str(), "anonymous" | "authenticated"),
                // media_library's `hook_image_style_access()`: its fallback
                // style cannot be deleted.
                ("image_style", "delete") => {
                    id == "media_library" && site.module_enabled("media_library")
                }
                ("filter_format", "disable") => {
                    let fallback = read("filter.settings".into())
                        .await?
                        .and_then(|s| s.get("fallback_format").map(access::php_text));
                    fallback.as_deref() == Some(id.as_str())
                }
                _ => false,
            };
            if forbidden {
                return Ok(Some(access::AccessResult::Forbidden));
            }
            Ok(Some(access::AccessResult::allowed_if(
                permissions.has(permission),
            )))
        }
        _ => Ok(None),
    }
}

/// `EntityCreateAccessCheck` (`_entity_create_access: node:{node_type}`) and
/// `EntityCreateAnyAccessCheck` (`_entity_create_any_access: node`: allowed
/// when one bundle may be created). Only nodes; `None`: not implemented.
async fn entity_create_access(
    site: &HttpSite,
    spec: &str,
    raw: &rupal_php_compat::PhpArray,
    account: &UserSession,
) -> Result<Option<access::AccessResult>, String> {
    let entity_type = spec.split_once(':').map_or(spec, |(t, _)| t);
    // WorkspaceAccessControlHandler::checkCreateAccess().
    if entity_type == "workspace" {
        let permissions = load_permissions(site, account).await?;
        return Ok(Some(access::AccessResult::allowed_if(
            permissions.has("administer workspaces") || permissions.has("create workspace"),
        )));
    }
    // workspaces' EntityAccess::entityCreateAccess(), or'ed with the handler.
    let hook = if site.module_enabled("workspaces") {
        let permissions = load_permissions(site, account).await?;
        crate::workspaces::entity_access_hook(entity_type, "create", account, &permissions)
            .unwrap_or(access::AccessResult::Neutral)
    } else {
        access::AccessResult::Neutral
    };
    Ok(entity_create_access_handler(site, spec, raw, account)
        .await?
        .map(|r| r.or_if(hook)))
}

/// The `checkCreateAccess()` of the access control handlers of
/// [`entity_create_access`].
async fn entity_create_access_handler(
    site: &HttpSite,
    spec: &str,
    raw: &rupal_php_compat::PhpArray,
    account: &UserSession,
) -> Result<Option<access::AccessResult>, String> {
    let (entity_type, bundle_spec) = spec.split_once(':').unwrap_or((spec, ""));
    // TermAccessControlHandler::checkCreateAccess() and the vocabulary's
    // admin permission (modules/taxonomy).
    if entity_type == "taxonomy_term" || entity_type == "taxonomy_vocabulary" {
        let permissions = load_permissions(site, account).await?;
        let name = bundle_spec.trim_matches(['{', '}']);
        let bundle = raw
            .get(name)
            .map(access::php_text)
            .unwrap_or_else(|| bundle_spec.to_owned());
        let allowed = permissions.has("administer taxonomy")
            || (entity_type == "taxonomy_term"
                && permissions.has(&format!("create terms in {bundle}")));
        return Ok(Some(access::AccessResult::allowed_if(allowed)));
    }
    // EntityCreateAnyAccessCheck for block content: the bundle entity
    // type's create access (`administer block types`), then any bundle the
    // user can create.
    if entity_type == "block_content" && bundle_spec.is_empty() {
        let permissions = load_permissions(site, account).await?;
        if permissions.has("administer block types") {
            return Ok(Some(access::AccessResult::Allowed));
        }
        let bundles = rupal_config::DatabaseStorage::new(&site.conn)
            .list_all("", "block_content.type.")
            .await
            .map_err(|e| e.to_string())?;
        let allowed = bundles.iter().any(|n| {
            let bundle = n.trim_start_matches("block_content.type.");
            permissions.has(&format!("create {bundle} block content"))
                || permissions.has("administer block content")
        });
        return Ok(Some(if allowed {
            access::AccessResult::Allowed
        } else {
            access::AccessResult::Neutral
        }));
    }
    // BlockContentAccessControlHandler::checkCreateAccess() for one bundle.
    if entity_type == "block_content" && !bundle_spec.is_empty() {
        let name = bundle_spec.trim_matches(['{', '}']);
        let bundle = raw
            .get(name)
            .map(access::php_text)
            .unwrap_or_else(|| bundle_spec.to_owned());
        let permissions = load_permissions(site, account).await?;
        return Ok(Some(access::AccessResult::allowed_if(
            permissions.has(&format!("create {bundle} block content"))
                || permissions.has("administer block content"),
        )));
    }
    // MediaAccessControlHandler::checkCreateAccess(): one bundle, or
    // any bundle (`entity.media.add_page`: the media type's admin
    // permission or one creatable bundle); media types: their admin
    // permission.
    if entity_type == "media" || entity_type == "media_type" {
        let permissions = load_permissions(site, account).await?;
        let create = |bundle: &str| {
            permissions.has("administer media")
                || permissions.has("create media")
                || permissions.has(&format!("create {bundle} media"))
        };
        let allowed = if entity_type == "media_type" {
            permissions.has("administer media types")
        } else if bundle_spec.is_empty() {
            permissions.has("administer media types")
                || rupal_config::DatabaseStorage::new(&site.conn)
                    .list_all("", "media.type.")
                    .await
                    .map_err(|e| e.to_string())?
                    .iter()
                    .any(|n| create(n.trim_start_matches("media.type.")))
        } else {
            let name = bundle_spec.trim_matches(['{', '}']);
            let bundle = raw
                .get(name)
                .map(access::php_text)
                .unwrap_or_else(|| bundle_spec.to_owned());
            create(&bundle)
        };
        return Ok(Some(access::AccessResult::allowed_if(allowed)));
    }
    if entity_type != "node" {
        let permissions = load_permissions(site, account).await?;
        return Ok(access::admin_permission_create_access(spec, &permissions));
    }
    let Some(t) = rupal_entity::entity_type::entity_type("node") else {
        return Ok(None);
    };
    let account = rupal_access::Account::load(
        &site.conn,
        account.clone(),
        rupal_access::AccessPolicyProcessor::default(),
    )
    .await
    .map_err(|e| e.to_string())?;
    // EntityCreateAnyAccessCheck: a user who may create node types may open
    // the add page (it links to "Add content type" when there is none).
    if bundle_spec.is_empty()
        && account
            .permissions
            .has_permission("administer content types")
    {
        return Ok(Some(access::AccessResult::Allowed));
    }
    let bundles: Vec<String> = if bundle_spec.is_empty() {
        rupal_config::DatabaseStorage::new(&site.conn)
            .list_all("", "node.type.")
            .await
            .map_err(|e| e.to_string())?
            .into_iter()
            .map(|n| n.trim_start_matches("node.type.").to_owned())
            .collect()
    } else {
        // `{node_type}`: the raw route parameter.
        let name = bundle_spec.trim_matches(['{', '}']);
        let bundle = raw
            .get(name)
            .map(access::php_text)
            .unwrap_or_else(|| bundle_spec.to_owned());
        vec![bundle]
    };
    let mut result = access::AccessResult::Neutral;
    for bundle in &bundles {
        let r = rupal_entity::access::create_access(t, Some(bundle), &account).kind();
        if r == access::AccessResult::Allowed {
            return Ok(Some(r));
        }
        if r == access::AccessResult::Forbidden {
            result = r;
        }
    }
    Ok(Some(result))
}

/// The node create access results of the menu link access checks:
/// `node` (`_entity_create_any_access`) and `node:<bundle>` for each node
/// type (`_entity_create_access: node:{node_type}`).
pub(crate) async fn node_create_access_all(
    site: &HttpSite,
    account: &UserSession,
    linked_bundles: &[String],
) -> Result<Vec<(String, access::AccessResult)>, String> {
    let Some(t) = rupal_entity::entity_type::entity_type("node") else {
        return Ok(Vec::new());
    };
    let account = rupal_access::Account::load(
        &site.conn,
        account.clone(),
        rupal_access::AccessPolicyProcessor::default(),
    )
    .await
    .map_err(|e| e.to_string())?;
    let bundles: Vec<String> = rupal_config::DatabaseStorage::new(&site.conn)
        .list_all("", "node.type.")
        .await
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(|n| n.trim_start_matches("node.type.").to_owned())
        .collect();
    let mut out = Vec::new();
    let mut any = access::AccessResult::Neutral;
    // Links to a bundle that no longer exists (a `menu_tree` row that waits
    // for a menu rebuild): the `{node_type}` parameter cannot be upcast
    // (ParamNotConvertedException), so PHP denies access.
    for bundle in linked_bundles {
        if !bundles.contains(bundle) {
            out.push((format!("node:{bundle}"), access::AccessResult::Forbidden));
        }
    }
    for bundle in &bundles {
        let r = rupal_entity::access::create_access(t, Some(bundle), &account).kind();
        out.push((format!("node:{bundle}"), r));
        if any != access::AccessResult::Allowed
            && (r == access::AccessResult::Allowed || r == access::AccessResult::Forbidden)
        {
            any = r;
        }
    }
    // EntityCreateAnyAccessCheck: the node type create access first.
    if account
        .permissions
        .has_permission("administer content types")
    {
        any = access::AccessResult::Allowed;
    }
    out.push(("node".to_owned(), any));
    Ok(out)
}

/// `_entity_access: <spec>` (`node.view`, `user.update`, ...) of a route
/// with its raw parameters: the breadcrumb parents of a page (`page.rs`).
pub(crate) async fn entity_access_for(
    site: &HttpSite,
    spec: &str,
    raw: &rupal_php_compat::PhpArray,
    account: &UserSession,
    permissions: &Permissions,
) -> Result<Option<access::AccessResult>, String> {
    entity_access(site, spec, raw, account, permissions).await
}

/// `_entity_access: user.<operation>` for the precomputed local task access
/// of user pages (`page.rs`).
pub(crate) async fn user_access_for(
    site: &HttpSite,
    operation: &str,
    raw: &rupal_php_compat::PhpArray,
    account: &UserSession,
    permissions: &Permissions,
) -> Result<Option<access::AccessResult>, String> {
    entity_access(
        site,
        &format!("user.{operation}"),
        raw,
        account,
        permissions,
    )
    .await
}

/// [`config_entity_access`] for other modules of this crate.
pub(crate) async fn config_entity_access_for(
    site: &HttpSite,
    entity_type: &str,
    operation: &str,
    raw: &rupal_php_compat::PhpArray,
    permissions: &Permissions,
) -> Result<Option<access::AccessResult>, String> {
    config_entity_access(site, entity_type, operation, raw, permissions).await
}

/// [`node_access`] for other modules of this crate.
pub(crate) async fn node_access_for(
    site: &HttpSite,
    operation: &str,
    raw: &rupal_php_compat::PhpArray,
    account: &UserSession,
) -> Result<Option<access::AccessResult>, String> {
    node_access(site, operation, raw, account).await
}

/// `EntityAccessCheck` for nodes: `NodeAccessControlHandler::access()`
/// (`rupal_entity::access`) on the loaded default revision.
async fn node_access(
    site: &HttpSite,
    operation: &str,
    raw: &rupal_php_compat::PhpArray,
    account: &UserSession,
) -> Result<Option<access::AccessResult>, String> {
    content_entity_access(site, "node", operation, raw, account).await
}

/// [`content_entity_access`] for other modules of this crate.
pub(crate) async fn content_entity_access_for(
    site: &HttpSite,
    entity_type: &str,
    operation: &str,
    raw: &rupal_php_compat::PhpArray,
    account: &UserSession,
) -> Result<Option<access::AccessResult>, String> {
    content_entity_access(site, entity_type, operation, raw, account).await
}

/// `EntityAccessCheck` for a content entity type whose access handler is in
/// rupal-entity (`node`, `taxonomy_term`, `block_content`): the route parameter named like
/// the type, loaded and checked with `rupal_entity::access::access()`.
async fn content_entity_access(
    site: &HttpSite,
    entity_type: &str,
    operation: &str,
    raw: &rupal_php_compat::PhpArray,
    account: &UserSession,
) -> Result<Option<access::AccessResult>, String> {
    let Some(nid) = raw
        .get(entity_type)
        .map(access::php_text)
        .and_then(|v| v.parse::<i64>().ok())
    else {
        return Ok(None);
    };
    let Some(t) = rupal_entity::entity_type::entity_type(entity_type) else {
        return Ok(None);
    };
    let storage = rupal_entity::sql::SqlContentEntityStorage::new(&site.conn, t)
        .await
        .map_err(|e| e.to_string())?;
    let Some(node) = storage.load_entity(nid).await.map_err(|e| e.to_string())? else {
        return Ok(None);
    };
    let account = rupal_access::Account::load(
        &site.conn,
        account.clone(),
        rupal_access::AccessPolicyProcessor::default(),
    )
    .await
    .map_err(|e| e.to_string())?;
    let snapshot = rupal_kernel::RequestContext::with(|c| Arc::clone(&c.snapshot));
    let ctx = rupal_entity::access::EntityAccessContext {
        conn: &site.conn,
        hooks: snapshot.as_ref().map(|s| s.hooks()),
        multilingual: false,
        content_moderation: site.module_enabled("content_moderation"),
    };
    // `LatestRevisionCheck` (`_content_moderation_latest_version`).
    if operation == access::LATEST_VERSION {
        return rupal_entity::access::latest_version_access(&site.conn, &node, &account)
            .await
            .map(|r| Some(r.kind()))
            .map_err(|e| e.to_string());
    }
    match rupal_entity::access::access(&ctx, &node, operation, &account).await {
        Ok(result) => Ok(Some(result.kind())),
        Err(rupal_entity::access::EntityAccessError::Unsupported(_)) => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

/// `EntityAccessCheck` on the revision parameter `<type>_revision` of a
/// route: the revision loaded (`loadRevision()`) and checked with
/// `rupal_entity::access::access()`. `None`: not computed.
async fn content_revision_access(
    site: &HttpSite,
    entity_type: &str,
    operation: &str,
    raw: &rupal_php_compat::PhpArray,
    account: &UserSession,
) -> Result<Option<access::AccessResult>, String> {
    let Some(vid) = raw
        .get(format!("{entity_type}_revision").as_str())
        .map(access::php_text)
        .and_then(|v| v.parse::<i64>().ok())
    else {
        return Ok(None);
    };
    let Some(t) = rupal_entity::entity_type::entity_type(entity_type) else {
        return Ok(None);
    };
    let storage = rupal_entity::sql::SqlContentEntityStorage::new(&site.conn, t)
        .await
        .map_err(|e| e.to_string())?;
    let Some(revision) = storage
        .load_revision_entity(vid)
        .await
        .map_err(|e| e.to_string())?
    else {
        return Ok(None);
    };
    let account = rupal_access::Account::load(
        &site.conn,
        account.clone(),
        rupal_access::AccessPolicyProcessor::default(),
    )
    .await
    .map_err(|e| e.to_string())?;
    let snapshot = rupal_kernel::RequestContext::with(|c| Arc::clone(&c.snapshot));
    let ctx = rupal_entity::access::EntityAccessContext {
        conn: &site.conn,
        hooks: snapshot.as_ref().map(|s| s.hooks()),
        multilingual: false,
        content_moderation: site.module_enabled("content_moderation"),
    };
    match rupal_entity::access::access(&ctx, &revision, operation, &account).await {
        Ok(result) => Ok(Some(result.kind())),
        Err(rupal_entity::access::EntityAccessError::Unsupported(_)) => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

/// The `_custom_access` callable of `comment.reply`.
const COMMENT_REPLY_ACCESS: &str =
    "Drupal\\comment\\Controller\\CommentController::replyFormAccess";

/// `CommentController::replyFormAccess()`: `post
/// comments`, the host's comment field open (status 2), `view` access to the
/// host; with `{pid}` also `access comments` and a published parent comment
/// of the same host. Only node hosts (`None` for others: not computed).
/// `CommentController::commentPermalink()`: the commented node's view access (403), the display page of
/// the comment (`CommentStorage::getDisplayOrdinal()` with the field's
/// `default_mode` and `per_page`), then the node page as a sub-request:
/// the controller of `entity.node.canonical` with `page` in the query, the
/// main request's path (`currentPath` is `comment/<cid>`) and no BigPipe.
async fn comment_permalink(
    site: &HttpSite,
    account: &UserSession,
    main: crate::page::MainRequest<'_>,
    raw: &rupal_php_compat::PhpArray,
    request: Arc<rupal_page::ControllerRequest>,
) -> Response {
    let cid = raw
        .get("comment")
        .map(access::php_text)
        .and_then(|c| c.parse::<i64>().ok())
        .unwrap_or(0);
    let row = match site
        .conn
        .fetch_all(
            "SELECT [c].[entity_type], [c].[entity_id], [c].[field_name], [n].[type] AS [bundle] FROM {comment_field_data} [c] LEFT JOIN {node} [n] ON [n].[nid] = [c].[entity_id] AND [c].[entity_type] = 'node' WHERE [c].[cid] = :cid AND [c].[default_langcode] = 1",
            &rupal_database::args![":cid" => cid],
        )
        .await
    {
        Ok(rows) => rows.into_iter().next(),
        Err(e) => return internal_error(&e.to_string()),
    };
    let text = |r: &rupal_database::Row, k: &str| {
        r.get(k)
            .and_then(rupal_database::Value::to_php_string)
            .unwrap_or_default()
    };
    let Some(row) =
        row.filter(|r| text(r, "entity_type") == "node" && !text(r, "bundle").is_empty())
    else {
        return not_implemented(
            "entity.comment.canonical",
            "comment permalink of a non-node host",
        );
    };
    let nid = text(&row, "entity_id");
    let mut raw_node = rupal_php_compat::PhpArray::new();
    raw_node.insert("node", rupal_php_compat::Value::str(&nid));
    let permissions = match load_permissions(site, account).await {
        Ok(p) => p,
        Err(e) => return internal_error(&e),
    };
    let view = match node_access(site, "view", &raw_node, account).await {
        Ok(v) => v.unwrap_or(access::AccessResult::Neutral),
        Err(e) => return internal_error(&e),
    };
    if view != access::AccessResult::Allowed {
        let main = crate::page::MainRequest {
            route: Some("entity.comment.canonical"),
            ..main
        };
        return page_response(
            site,
            account,
            main,
            "system.403",
            StatusCode::FORBIDDEN,
            "entity.comment.canonical",
            request,
        )
        .await;
    }
    let field = format!(
        "field.field.node.{}.{}",
        text(&row, "bundle"),
        text(&row, "field_name")
    );
    let setting =
        |v: Option<String>, default: i64| v.and_then(|s| s.parse::<i64>().ok()).unwrap_or(default);
    let mode = setting(
        config_value(site, &field, &["settings", "default_mode"]).await,
        1,
    );
    let per_page = setting(
        config_value(site, &field, &["settings", "per_page"]).await,
        50,
    );
    let ordinal =
        match display_ordinal(site, cid, mode, permissions.has("administer comments")).await {
            Ok(o) => o,
            Err(e) => return internal_error(&e),
        };
    let page = if per_page > 1 {
        ordinal / per_page
    } else {
        ordinal
    };
    // `$request->query->set('page', $page)` on the main request, and the
    // sub-request's query.
    let mut query: Vec<(String, String)> = main
        .query
        .iter()
        .filter(|(k, _)| k != "page")
        .cloned()
        .collect();
    query.push(("page".to_owned(), page.to_string()));
    let main = crate::page::MainRequest {
        route: Some("entity.node.canonical"),
        sub_request_path: Some(format!("/node/{nid}")),
        query_set: vec![("page".to_owned(), rupal_php_compat::Value::Int(page))],
        raw_parameters: vec![("node".to_owned(), nid.clone())],
        raw: raw_node,
        query,
        ..main
    };
    page_response(
        site,
        account,
        main,
        "entity.node.canonical",
        StatusCode::OK,
        "entity.comment.canonical",
        request,
    )
    .await
}

/// `CommentStorage::getDisplayOrdinal()`: the 0-based position of a comment
/// in its thread (flat: by cid; threaded: by `thread` without the trailing
/// slash); unpublished comments count for `administer comments` only.
async fn display_ordinal(
    site: &HttpSite,
    cid: i64,
    mode: i64,
    administer: bool,
) -> Result<i64, String> {
    let order = if mode == 0 {
        "[c1].[cid] < :cid"
    } else {
        "SUBSTRING([c1].[thread], 1, (LENGTH([c1].[thread]) - 1)) < SUBSTRING([c2].[thread], 1, (LENGTH([c2].[thread]) - 1))"
    };
    let status = if administer {
        ""
    } else {
        " AND [c1].[status] = 1"
    };
    let sql = format!(
        "SELECT COUNT(*) AS [count] FROM {{comment_field_data}} [c1] INNER JOIN {{comment_field_data}} [c2] ON [c2].[entity_id] = [c1].[entity_id] AND [c2].[entity_type] = [c1].[entity_type] AND [c2].[field_name] = [c1].[field_name] WHERE [c2].[cid] = :cid{status} AND {order} AND [c1].[default_langcode] = 1 AND [c2].[default_langcode] = 1"
    );
    Ok(site
        .conn
        .fetch_field(&sql, &rupal_database::args![":cid" => cid])
        .await
        .map_err(|e| e.to_string())?
        .and_then(|v| {
            v.as_i64()
                .or_else(|| v.to_php_string().and_then(|s| s.parse().ok()))
        })
        .unwrap_or(0))
}

async fn comment_reply_access(
    site: &HttpSite,
    raw: &rupal_php_compat::PhpArray,
    account: &UserSession,
    permissions: &Permissions,
) -> Result<Option<access::AccessResult>, String> {
    let text = |k: &str| raw.get(k).map(access::php_text).unwrap_or_default();
    if text("entity_type") != "node" || !site.module_enabled("comment") {
        return Ok(None);
    }
    let Ok(nid) = text("entity").parse::<i64>() else {
        return Ok(None);
    };
    let field = text("field_name");
    // The comment field must exist on the node type (PHP: 404 otherwise).
    let table = format!("node__{field}");
    if field.is_empty()
        || !field
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        return Ok(Some(access::AccessResult::Forbidden));
    }
    let status = site
        .conn
        .fetch_field(
            &format!("SELECT [{field}_status] FROM {{{table}}} WHERE [entity_id] = :nid AND [deleted] = 0"),
            &rupal_database::args![":nid" => nid],
        )
        .await
        .map_err(|e| e.to_string())?
        .and_then(|v| v.as_i64().or_else(|| v.to_php_string().and_then(|s| s.parse().ok())));
    // CommentFieldItemList::get(): a node saved before the field existed has
    // no row; its status is the field's default value.
    let status = match status {
        Some(s) => Some(s),
        None => {
            let bundle = site
                .conn
                .fetch_field(
                    "SELECT [type] FROM {node} WHERE [nid] = :nid",
                    &rupal_database::args![":nid" => nid],
                )
                .await
                .map_err(|e| e.to_string())?
                .and_then(|v| v.to_php_string())
                .unwrap_or_default();
            rupal_config::DatabaseStorage::new(&site.conn)
                .read("", &format!("field.field.node.{bundle}.{field}"))
                .await
                .map_err(|e| e.to_string())?
                .and_then(|c| comment_default_status(&c))
        }
    };
    let mut raw_node = rupal_php_compat::PhpArray::new();
    raw_node.insert("node", rupal_php_compat::Value::Int(nid));
    let view = node_access(site, "view", &raw_node, account)
        .await?
        .unwrap_or(access::AccessResult::Neutral);
    let mut result = access::AccessResult::allowed_if(permissions.has("post comments"))
        .and_if(access::AccessResult::allowed_if(status == Some(2)))
        .and_if(view);
    let pid = text("pid");
    if let Ok(pid) = pid.parse::<i64>()
        && pid > 0
    {
        let parent = site
            .conn
            .fetch_all(
                "SELECT [status], [entity_id] FROM {comment_field_data} WHERE [cid] = :cid AND [default_langcode] = 1",
                &rupal_database::args![":cid" => pid],
            )
            .await
            .map_err(|e| e.to_string())?;
        let ok = parent.first().is_some_and(|r| {
            let int = |k: &str| {
                r.get(k).and_then(|v| {
                    v.as_i64()
                        .or_else(|| v.to_php_string().and_then(|s| s.parse().ok()))
                })
            };
            int("status") == Some(1) && int("entity_id") == Some(nid)
        });
        result = result
            .and_if(access::AccessResult::allowed_if(
                permissions.has("access comments"),
            ))
            .and_if(access::AccessResult::allowed_if(ok));
    }
    Ok(Some(result))
}

/// `default_value[0].status` of a comment field config.
fn comment_default_status(field: &rupal_php_compat::Value) -> Option<i64> {
    let first = field.get("default_value")?.as_array()?.get(0i64)?;
    let status = first.get("status")?;
    Some(match status {
        rupal_php_compat::Value::Int(i) => *i,
        other => access::php_text(other).trim().parse().unwrap_or(0),
    })
}

/// `BlockContentIsReusableAccessCheck` (`_block_content_reusable`): allowed
/// when the route's `block_content` is reusable, else neutral.
async fn block_content_reusable(
    site: &HttpSite,
    raw: &rupal_php_compat::PhpArray,
) -> Result<Option<access::AccessResult>, String> {
    let Some(id) = raw
        .get("block_content")
        .map(access::php_text)
        .and_then(|v| v.parse::<i64>().ok())
    else {
        return Ok(Some(access::AccessResult::Neutral));
    };
    let reusable = site
        .conn
        .fetch_field(
            "SELECT [reusable] FROM {block_content_field_data} WHERE [id] = :id AND [default_langcode] = 1",
            &rupal_database::args![":id" => id],
        )
        .await
        .map_err(|e| e.to_string())?
        .and_then(|v| v.as_i64());
    Ok(Some(if reusable == Some(1) {
        access::AccessResult::Allowed
    } else {
        access::AccessResult::Neutral
    }))
}

/// A string value of a config object (`config.factory`, no overrides).
/// The names of the enabled entity view and form displays
/// (`core.entity_view_display.*`, `core.entity_form_display.*` with
/// `status: true`) for `ViewModeAccessCheck` / `FormModeAccessCheck`.
pub(crate) async fn enabled_displays(site: &HttpSite) -> Result<Vec<String>, String> {
    let storage = rupal_config::DatabaseStorage::cached(&site.conn);
    let names = storage
        .list_all_prefixes(
            "",
            &["core.entity_view_display.", "core.entity_form_display."],
        )
        .await
        .map_err(|e| e.to_string())?;
    let data = storage
        .read_multiple("", &names)
        .await
        .map_err(|e| e.to_string())?;
    Ok(data
        .into_iter()
        .filter(|(_, v)| matches!(v.get("status"), Some(rupal_php_compat::Value::Bool(true))))
        .map(|(name, _)| name)
        .collect())
}

/// The config field storages that `FieldReuseAccessCheck` counts (see
/// [`access::ReusableStorage`]).
pub(crate) async fn reusable_field_storages(
    site: &HttpSite,
) -> Result<Vec<access::ReusableStorage>, String> {
    let storage = rupal_config::DatabaseStorage::cached(&site.conn);
    let names = storage
        .list_all_prefixes("", &["field.storage.", "field.field."])
        .await
        .map_err(|e| e.to_string())?;
    let storages: Vec<String> = names
        .iter()
        .filter(|n| n.starts_with("field.storage."))
        .cloned()
        .collect();
    let data = storage
        .read_multiple("", &storages)
        .await
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for (name, d) in data {
        let locked = matches!(d.get("locked"), Some(rupal_php_compat::Value::Bool(true)));
        let field_type = d
            .get("type")
            .and_then(rupal_php_compat::Value::as_str)
            .unwrap_or_default();
        let no_ui = rupal_entity::field_type::field_type(field_type).is_some_and(|t| t.no_ui);
        let Some((entity_type, field_name)) =
            name.trim_start_matches("field.storage.").split_once('.')
        else {
            continue;
        };
        if locked || no_ui {
            continue;
        }
        let prefix = format!("field.field.{entity_type}.");
        let suffix = format!(".{field_name}");
        let bundles = names
            .iter()
            .filter_map(|n| {
                n.strip_prefix(prefix.as_str())?
                    .strip_suffix(suffix.as_str())
            })
            .filter(|b| !b.contains('.'))
            .map(str::to_owned)
            .collect();
        out.push(access::ReusableStorage {
            entity_type: entity_type.to_owned(),
            bundles,
        });
    }
    Ok(out)
}

pub(crate) async fn config_value(site: &HttpSite, name: &str, keys: &[&str]) -> Option<String> {
    let storage = rupal_config::DatabaseStorage::cached(&site.conn);
    let data = storage.read("", name).await.ok().flatten()?;
    let mut v = &data;
    for k in keys {
        v = v.get(k)?;
    }
    v.as_str().map(str::to_owned)
}

/// `PathProcessorFront`: `/` is `system.site:page.front` without its query
/// string and fragment; an empty value is a 404 (`None`).
async fn front_page(site: &HttpSite) -> Option<String> {
    let front = config_value(site, "system.site", &["page", "front"]).await?;
    let path = front.split(['?', '#']).next().unwrap_or_default();
    (!path.is_empty()).then(|| path.to_owned())
}

/// The `kernel.exception` subscribers for HTML: the user module's
/// `AccessDeniedSubscriber` (redirects), then the default HTML pages.
fn exception_response(
    site: &HttpSite,
    account: &UserSession,
    e: KernelException,
    host: &str,
    format: &str,
) -> Response {
    match e {
        KernelException::NotFound(_) => drupal_page(StatusCode::NOT_FOUND, "Page not found"),
        KernelException::MethodNotAllowed(methods) => {
            let mut r = drupal_page(StatusCode::METHOD_NOT_ALLOWED, "Client error");
            if let Ok(v) = HeaderValue::from_str(&methods.join(", ")) {
                r.headers_mut().insert(header::ALLOW, v);
            }
            r
        }
        KernelException::UnsupportedMediaType => {
            drupal_page(StatusCode::UNSUPPORTED_MEDIA_TYPE, "Client error")
        }
        KernelException::NotAcceptable(_) => {
            drupal_page(StatusCode::NOT_ACCEPTABLE, "Client error")
        }
        KernelException::AccessDenied(route, _) => {
            // The user module's AccessDeniedSubscriber (priority 75) runs
            // before CsrfExceptionSubscriber (0).
            let to = if format != "html" {
                None
            } else if site.module_enabled("user")
                && let Some(to) = access_denied_redirect(&route, account)
            {
                Some(format!("http://{host}{to}"))
            } else {
                // `Url::toString()`: a relative URL, as PHP sends it.
                csrf_confirm_redirect(site, &route)
            };
            if let Some(to) = to {
                return redirect_response(StatusCode::FOUND, &to);
            }
            drupal_page(StatusCode::FORBIDDEN, "Access denied")
        }
        KernelException::NotImplemented(route, reason) => not_implemented(&route, &reason),
        KernelException::Internal(msg) => internal_error(&msg),
    }
}

/// The HTTP exception of a router error for the exception subscribers of
/// the data formats (`RouterListener`'s messages).
fn format_exception_of(
    e: &KernelException,
    method: &str,
    http_host: &str,
    path: &str,
    raw_query: &str,
    referer: Option<&str>,
    content_type: Option<&str>,
) -> crate::format_exception::FormatException {
    use crate::format_exception::FormatException;
    // `$request->getUriForPath($request->getPathInfo())`.
    let uri = format!("http://{http_host}{path}");
    match e {
        KernelException::NotFound(kind) => {
            let message = match kind {
                NotFound::ParamNotConverted(m) => m.clone(),
                NotFound::NoRoutes | NotFound::NoMatch => {
                    let mut m = format!("No route found for \"{method} {uri}\"");
                    if let Some(r) = referer.filter(|r| !r.is_empty()) {
                        m.push_str(&format!(" (from \"{r}\")"));
                    }
                    m
                }
            };
            FormatException::routing(
                StatusCode::NOT_FOUND,
                message,
                matches!(kind, NotFound::NoRoutes),
            )
        }
        KernelException::MethodNotAllowed(methods) => FormatException::routing(
            StatusCode::METHOD_NOT_ALLOWED,
            format!(
                "No route found for \"{method} {uri}\": Method Not Allowed (Allow: {})",
                methods.join(", ")
            ),
            false,
        )
        .header("allow", methods.join(", ")),
        KernelException::UnsupportedMediaType => FormatException::routing(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            match content_type {
                Some(c) => format!("No route found that matches \"Content-Type: {c}\""),
                None => "No \"Content-Type\" request header specified.".to_owned(),
            },
            false,
        ),
        KernelException::NotAcceptable(formats) => {
            let fe = FormatException::routing(
                StatusCode::NOT_ACCEPTABLE,
                format!(
                    "No route found for the specified format. Supported formats: {}.",
                    formats.join(", ")
                ),
                false,
            );
            if formats.is_empty() {
                fe
            } else {
                fe.header(
                    "link",
                    crate::format_exception::alternate_links(http_host, path, raw_query, formats),
                )
            }
        }
        KernelException::AccessDenied(_, reason) => {
            FormatException::routing(StatusCode::FORBIDDEN, reason.clone(), true)
        }
        KernelException::NotImplemented(..) | KernelException::Internal(_) => {
            FormatException::routing(StatusCode::INTERNAL_SERVER_ERROR, String::new(), false)
        }
    }
}

/// `CsrfExceptionSubscriber::on403()`: a route with a `_csrf_token`
/// requirement and the option `_csrf_confirm_form_route` redirects to the
/// path of the confirm form route.
fn csrf_confirm_redirect(site: &HttpSite, route: &str) -> Option<String> {
    let provider = site.routes.router().provider();
    let entry = provider.route_by_name(route)?;
    entry.route.requirement("_csrf_token")?;
    let confirm = entry
        .route
        .option("_csrf_confirm_form_route")
        .and_then(rupal_php_compat::Value::as_str)
        .filter(|s| !s.is_empty())?;
    Some(provider.route_by_name(confirm)?.route.path().to_owned())
}

/// `Drupal\user\EventSubscriber\AccessDeniedSubscriber::on403()`.
fn access_denied_redirect(route: &str, account: &UserSession) -> Option<String> {
    if account.is_authenticated() {
        return match route {
            "user.login" => Some(format!("/user/{}", account.id())),
            "user.register" => Some(format!("/user/{}/edit", account.id())),
            _ => None,
        };
    }
    match route {
        "user.page" => Some("/user/login".to_owned()),
        "user.logout" | "user.logout.confirm" => Some("/".to_owned()),
        _ => None,
    }
}

/// Test and parity login without a login form (`--debug-login` only).
async fn debug_endpoint(
    site: &HttpSite,
    session: &Session,
    path: &str,
    query: &std::collections::HashMap<String, String>,
) -> Response {
    match path {
        "/_rupal/debug/login" => {
            let name = query.get("name").map_or("", String::as_str);
            let auth = rupal_session::UserAuthentication::new(
                Arc::clone(&site.conn),
                Arc::new(rupal_password::PhpPassword::default()),
            );
            match auth.lookup_account(name).await {
                Ok(Some(account)) if account.status => {
                    rupal_session::auth::finalize_login(&site.sessions, session, &account).await;
                    (StatusCode::OK, format!("logged in as {}\n", account.name)).into_response()
                }
                Ok(_) => (StatusCode::NOT_FOUND, "no such active user\n").into_response(),
                Err(e) => internal_error(&e.to_string()),
            }
        }
        // Adds a messenger message (parity of `status_messages`).
        "/_rupal/debug/message" => {
            let kind = query.get("type").map_or("status", String::as_str);
            let text = query.get("text").map_or("", String::as_str);
            let message = if query.contains_key("markup") {
                rupal_session::messenger::Message::Markup(text.to_owned())
            } else {
                rupal_session::messenger::Message::Plain(text.to_owned())
            };
            rupal_session::messenger::Messenger::new(session).add_message(message, kind, false);
            (StatusCode::OK, "message added\n").into_response()
        }
        "/_rupal/debug/logout" => {
            session.clear();
            (StatusCode::OK, "logged out\n").into_response()
        }
        _ => (StatusCode::NOT_FOUND, "unknown debug endpoint\n").into_response(),
    }
}

/// The query string as a map (`$request->query`, first value wins).
fn parse_query(q: &str) -> std::collections::HashMap<String, String> {
    let mut out = std::collections::HashMap::new();
    for pair in q.split('&').filter(|p| !p.is_empty()) {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        let k =
            String::from_utf8_lossy(&rupal_routing::url_decode(k.as_bytes(), true)).into_owned();
        let v =
            String::from_utf8_lossy(&rupal_routing::url_decode(v.as_bytes(), true)).into_owned();
        out.entry(k).or_insert(v);
    }
    out
}

/// A Drupal error page (the HTML of `system.4xx`/`system.403`/`system.404`
/// is not rendered yet: Rupal has no theme layer).
fn drupal_page(status: StatusCode, title: &str) -> Response {
    let body = format!(
        "<!DOCTYPE html>\n<html lang=\"en\" dir=\"ltr\">\n<head><meta charset=\"utf-8\"><title>{title}</title></head>\n<body><h1>{title}</h1></body>\n</html>\n"
    );
    let mut r = (status, body).into_response();
    r.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/html; charset=utf-8"),
    );
    r
}

/// Symfony `RedirectResponse`: `Location`, and an HTML body that links to
/// the target (`text/html; charset=utf-8`).
pub(crate) fn redirect_response(status: StatusCode, url: &str) -> Response {
    // htmlspecialchars($url, ENT_QUOTES, 'UTF-8').
    let e = url
        .replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('\'', "&#039;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    let body = format!(
        "<!DOCTYPE html>\n<html>\n    <head>\n        <meta charset=\"UTF-8\" />\n        <meta http-equiv=\"refresh\" content=\"0;url=\'{e}\'\" />\n\n        <title>Redirecting to {e}</title>\n    </head>\n    <body>\n        Redirecting to <a href=\"{e}\">{e}</a>.\n    </body>\n</html>"
    );
    let mut r = (status, body).into_response();
    let h = r.headers_mut();
    if let Ok(v) = HeaderValue::from_str(url) {
        h.insert(header::LOCATION, v);
    }
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/html; charset=utf-8"),
    );
    r
}

/// 501 with the marker headers.
fn not_implemented(what: &str, reason: &str) -> Response {
    let body = format!("Rupal does not implement this yet: {what} ({reason}).\n");
    let mut r = (StatusCode::NOT_IMPLEMENTED, body).into_response();
    let h = r.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/plain; charset=utf-8"),
    );
    if let Ok(v) = HeaderValue::from_str(what) {
        h.insert(NOT_IMPLEMENTED_HEADER, v);
    }
    if let Ok(v) = HeaderValue::from_str(reason) {
        h.insert(NOT_IMPLEMENTED_REASON_HEADER, v);
    }
    r
}

/// The text of every 500 page (`FinalExceptionSubscriber::onException()`).
const UNEXPECTED_ERROR: &str = "The website encountered an unexpected error. Try again later.";

/// The internal detail of a 500 response of [`internal_error()`]: logged,
/// and shown only when `system.logging:error_level` displays errors
/// ([`final_exception()`], security review S-06).
#[derive(Debug, Clone)]
pub(crate) struct InternalErrorDetail(pub(crate) String);

/// A 500 response with PHP's generic text; the detail travels in the
/// response's extensions until [`final_exception()`] decides.
pub(crate) fn internal_error(message: &str) -> Response {
    let mut r = (
        StatusCode::INTERNAL_SERVER_ERROR,
        rupal_string_translation::translate(UNEXPECTED_ERROR, "").into_owned(),
    )
        .into_response();
    r.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/plain; charset=utf-8"),
    );
    r.extensions_mut()
        .insert(InternalErrorDetail(message.to_owned()));
    r
}

/// `error_displayable()` of an exception for the error level (`hide`,
/// `some`, `all`, `verbose`): every level but `hide` displays it (`some`
/// hides only notices and strict warnings).
pub(crate) fn error_displayable(error_level: &str) -> bool {
    error_level != "hide"
}

/// `_drupal_get_error_level()`: `system.logging:error_level` with the
/// overrides of `settings.php` (`$config`); `all` when it is empty; the
/// override or `hide` when the configuration cannot be read.
async fn error_level(site: &HttpSite) -> String {
    let overridden = site
        .settings
        .config_overrides
        .get("system.logging")
        .and_then(|l| l.get("error_level"))
        .and_then(rupal_php_compat::Value::as_str)
        .map(str::to_owned);
    let stored = rupal_config::DatabaseStorage::cached(&site.conn)
        .read("", "system.logging")
        .await;
    let level = match stored {
        Ok(data) => overridden.or_else(|| {
            data.as_ref()
                .and_then(|d| d.get("error_level"))
                .and_then(rupal_php_compat::Value::as_str)
                .map(str::to_owned)
        }),
        Err(_) => Some(overridden.unwrap_or_else(|| "hide".to_owned())),
    };
    level
        .filter(|l| !l.is_empty())
        .unwrap_or_else(|| "all".to_owned())
}

/// `FinalExceptionSubscriber::onException()` for the 500 responses of
/// [`internal_error()`]: the detail goes to the server log (stderr) and
/// is shown after PHP's generic text only when the error level displays
/// errors (security review S-06; PHP prints `%type: @message in
/// %function (line %line of %file).`, Rupal the message).
async fn final_exception(site: &HttpSite, path: &str, mut response: Response) -> Response {
    let Some(InternalErrorDetail(detail)) = response.extensions_mut().remove() else {
        return response;
    };
    eprintln!("rupal: 500 {path}: {detail}");
    if !error_displayable(&error_level(site).await) {
        return response;
    }
    let body = format!(
        "{}<br><br>{}",
        rupal_string_translation::translate(UNEXPECTED_ERROR, ""),
        rupal_component::html::escape(&detail)
    );
    let (mut parts, _) = response.into_parts();
    parts.headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/html; charset=utf-8"),
    );
    parts.headers.remove(header::CONTENT_LENGTH);
    Response::from_parts(parts, Body::from(body))
}

#[cfg(test)]
mod tests {
    use super::{ByteRange, byte_range};

    /// nginx's answers for a 10-byte file (`ngx_http_range_filter_module`).
    #[test]
    fn byte_ranges_like_nginx() {
        assert_eq!(byte_range(None, 10), ByteRange::Full);
        assert_eq!(byte_range(Some("bytes=0-3"), 10), ByteRange::Partial(0, 3));
        assert_eq!(byte_range(Some("bytes=4-"), 10), ByteRange::Partial(4, 9));
        assert_eq!(byte_range(Some("bytes=-3"), 10), ByteRange::Partial(7, 9));
        assert_eq!(byte_range(Some("bytes=-30"), 10), ByteRange::Partial(0, 9));
        assert_eq!(byte_range(Some("bytes=5-99"), 10), ByteRange::Partial(5, 9));
        assert_eq!(byte_range(Some("bytes=10-"), 10), ByteRange::Unsatisfiable);
        assert_eq!(byte_range(Some("bytes=5-2"), 10), ByteRange::Unsatisfiable);
        assert_eq!(byte_range(Some("bytes=-0"), 10), ByteRange::Unsatisfiable);
        assert_eq!(byte_range(Some("bytes=0-1,4-5"), 10), ByteRange::Full);
        assert_eq!(byte_range(Some("items=0-1"), 10), ByteRange::Full);
        assert_eq!(byte_range(Some("bytes=x-1"), 10), ByteRange::Full);
        assert_eq!(byte_range(Some("bytes=-"), 10), ByteRange::Full);
    }
}
