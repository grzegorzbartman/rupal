//! The HTTP exceptions of a request in a non-HTML format on a Rupal site (`standard` on SQLite, then `rupal
//! pm:install rest serialization`, `rest.resource.entity.node` with GET,
//! POST, PATCH and DELETE in `json`), served in process:
//!
//! - the router's 404 (`No route found for "GET http://..."`, with the
//!   referer; a `CacheableResponse`: the page cache stores it), the
//!   parameter converter's 404, the 405 with `Allow`, the format filter's 406
//!   with its `Link` header, a route access denial's 403 with the access
//!   result's reason, in `json` and `xml` (serialization's
//!   `DefaultExceptionSubscriber`);
//! - `MainContentViewSubscriber`'s 406 of a render array in a data format;
//! - `FinalExceptionSubscriber::on4xx()`'s plain text in a format without an
//!   encoder;
//! - unchanged: the REST resource's own response and the HTML 404 page.
//!
//! The PHP parity of the same errors: `parity/jsonapi/rest.jsonl`,
//! `rest-xml.jsonl` and `parity/views-plugins/rest_export/` (scratch sites).
//! No Drupal file is read.

// Integration test helpers may unwrap and panic.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use axum::body::Body;
use axum::http::{Request, header};
use rupal_database::{Connection, ConnectionOptions};
use rupal_entity::save::SaveContext;
use rupal_entity::sql::SqlContentEntityStorage;
use rupal_php_compat::{PhpArray, Value};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use tower::ServiceExt;

// The modules of the `rupal` binary (crates/rupal-cli/src/main.rs).
rupal_kernel::link_modules!(
    rupal_module_announcements_feed,
    rupal_module_automated_cron,
    rupal_module_basic_auth,
    rupal_module_big_pipe,
    rupal_module_content_moderation,
    rupal_module_contextual,
    rupal_module_block,
    rupal_module_block_content,
    rupal_module_comment,
    rupal_module_config_translation,
    rupal_module_content_translation,
    rupal_module_ckeditor5,
    rupal_module_editor,
    rupal_module_dblog,
    rupal_module_field_ui,
    rupal_module_link,
    rupal_module_locale,
    rupal_module_menu_link_content,
    rupal_module_menu_ui,
    rupal_module_migrate,
    rupal_module_navigation,
    rupal_module_file,
    rupal_module_filter,
    rupal_module_help,
    rupal_module_image,
    rupal_module_jsonapi,
    rupal_module_language,
    rupal_module_layout_builder,
    rupal_module_layout_discovery,
    rupal_module_media,
    rupal_module_media_library,
    rupal_module_node,
    rupal_module_responsive_image,
    rupal_module_rest,
    rupal_module_rupal_migrate_test,
    rupal_module_rupal_parity,
    rupal_module_serialization,
    rupal_module_standard,
    rupal_module_system,
    rupal_module_taxonomy,
    rupal_module_update,
    rupal_module_user,
    rupal_module_views,
    rupal_module_views_ui,
    rupal_module_workflows,
    rupal_module_workspaces,
    rupal_module_workspaces_ui
);

const XML: &str = "text/xml; charset=utf-8";
const DECL: &str = "<?xml version=\"1.0\"?>\n";
const NO_CACHE: &str = "must-revalidate, no-cache, private";

fn rupal(dir: &Path, args: &[&str]) {
    let out = Command::new(env!("CARGO_BIN_EXE_rupal"))
        .args(["--settings", "settings.toml"])
        .args(args)
        .current_dir(dir)
        .env_remove("RUPAL_DATABASE_URL")
        .env_remove("RUPAL_HASH_SALT")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "rupal {args:?}: {}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

/// Installs `standard` with rest and serialization.
fn install() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rupal-format-exc-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for d in ["files", "private", "tmp"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    std::fs::write(
        dir.join("settings.toml"),
        format!(
            "hash_salt = \"rupal-format-exc-salt-0123456789abcdef\"\n\
             file_public_path = \"files\"\n\
             file_private_path = \"{d}/private\"\n\
             file_temp_path = \"{d}/tmp\"\n\n\
             [databases.default.default]\n\
             driver = \"sqlite\"\n\
             database = \"{d}/db.sqlite\"\n",
            d = dir.display()
        ),
    )
    .unwrap();
    rupal(
        &dir,
        &[
            "site:install",
            "standard",
            "--account-pass",
            "admin",
            "--site-name",
            "Rupal",
        ],
    );
    rupal(&dir, &["pm:install", "rest", "serialization", "-y"]);
    dir
}

async fn connect(dir: &Path) -> Arc<Connection> {
    Arc::new(
        Connection::connect(
            &format!("sqlite://{}", dir.join("db.sqlite").display()),
            ConnectionOptions::default(),
        )
        .await
        .unwrap(),
    )
}

async fn boot(dir: &Path, conn: &Arc<Connection>) -> axum::Router {
    let settings = rupal_cli::load_settings(Some(&dir.join("settings.toml"))).unwrap();
    let site = rupal_http::HttpSite::boot(
        settings,
        Arc::clone(conn),
        rupal_http::SiteOptions {
            site_root: Some(dir.to_path_buf()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    Arc::new(site).router()
}

struct Response {
    status: u16,
    headers: axum::http::HeaderMap,
    body: String,
}

impl Response {
    fn header(&self, name: &str) -> &str {
        self.headers
            .get(name)
            .map(|v| v.to_str().unwrap())
            .unwrap_or_default()
    }
}

/// An anonymous request.
async fn send(app: &axum::Router, method: &str, uri: &str, referer: Option<&str>) -> Response {
    let mut req = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::HOST, "127.0.0.1");
    if let Some(r) = referer {
        req = req.header(header::REFERER, r);
    }
    let r = app
        .clone()
        .oneshot(req.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = r.status().as_u16();
    let headers = r.headers().clone();
    let body = axum::body::to_bytes(r.into_body(), usize::MAX)
        .await
        .unwrap();
    Response {
        status,
        headers,
        body: String::from_utf8_lossy(&body).into_owned(),
    }
}

/// `Json::encode()`'s `JSON_HEX_APOS | JSON_HEX_QUOT` escapes of `'` and `"`
/// (written without escape sequences in the source).
fn hex(s: &str) -> String {
    let bs = char::from(92u8);
    s.replace('\'', &format!("{bs}u0027"))
        .replace('"', &format!("{bs}u0022"))
}

fn xml_message(message: &str) -> String {
    format!("{DECL}<response><message>{message}</message></response>\n")
}

async fn create_node(conn: &Connection, title: &str) -> i64 {
    let t = rupal_entity::entity_type::entity_type("node").unwrap();
    let storage = SqlContentEntityStorage::new(conn, t).await.unwrap();
    let time = rupal_kernel::ManualTime::new(1_767_225_600);
    let ctx = SaveContext {
        time: &time,
        current_user: 1,
        default_langcode: "en",
    };
    let values = vec![
        ("type".to_owned(), Value::str("page")),
        ("title".to_owned(), Value::str(title)),
        ("uid".to_owned(), Value::Int(1)),
        ("status".to_owned(), Value::Int(1)),
    ];
    let mut entity = storage.create(&values, &ctx).await.unwrap();
    storage.save(&mut entity, &ctx).await.unwrap()
}

fn list(items: &[&str]) -> Value {
    let mut a = PhpArray::new();
    for i in items {
        a.push(Value::str(i));
    }
    Value::Array(a)
}

/// `rest.resource.entity.node`: GET, POST, PATCH, DELETE in json.
async fn configure(conn: &Connection) {
    let mut configuration = PhpArray::new();
    configuration.insert("methods", list(&["GET", "POST", "PATCH", "DELETE"]));
    configuration.insert("formats", list(&["json"]));
    configuration.insert("authentication", list(&["cookie"]));
    let mut deps = PhpArray::new();
    deps.insert("module", list(&["node", "serialization", "user"]));
    let mut rest = PhpArray::new();
    rest.insert("uuid", Value::str("0c000000-0000-4000-8000-0000000000ac"));
    rest.insert("langcode", Value::str("en"));
    rest.insert("status", Value::Bool(true));
    rest.insert("dependencies", Value::Array(deps));
    rest.insert("id", Value::str("entity.node"));
    rest.insert("plugin_id", Value::str("entity:node"));
    rest.insert("granularity", Value::str("resource"));
    rest.insert("configuration", Value::Array(configuration));
    rupal_config::DatabaseStorage::cached(conn)
        .write("", "rest.resource.entity.node", &Value::Array(rest))
        .await
        .unwrap();
    rupal_cache::invalidate_tags_now(conn, &["config:rest.resource.entity.node".to_owned()])
        .await
        .unwrap();
}

async fn run() {
    let dir = install();
    let conn = connect(&dir).await;
    configure(&conn).await;
    let nid = create_node(&conn, "First page").await;
    let app = boot(&dir, &conn).await;

    // The router's 404 in json: RouterListener's message, a cacheable
    // response (the page cache stores it: MISS, then HIT).
    let r = send(&app, "GET", "/no-such-path?_format=json", None).await;
    assert_eq!(r.status, 404, "{}", r.body);
    assert_eq!(r.header("content-type"), "application/json");
    assert_eq!(
        r.body,
        format!(
            "{{\"message\":\"{}\"}}",
            hex(r#"No route found for "GET http:\/\/127.0.0.1\/no-such-path""#)
        )
    );
    assert_eq!(r.header("x-drupal-dynamic-cache"), "UNCACHEABLE (404)");
    assert_eq!(r.header("x-drupal-cache"), "MISS");
    assert_eq!(r.header("cache-control"), NO_CACHE);
    let again = send(&app, "GET", "/no-such-path?_format=json", None).await;
    assert_eq!(again.status, 404);
    assert_eq!(again.body, r.body);
    assert_eq!(again.header("x-drupal-cache"), "HIT");

    // In xml, with the referer.
    let r = send(
        &app,
        "GET",
        "/no-such-path?_format=xml",
        Some("http://example.com/a"),
    )
    .await;
    assert_eq!(r.status, 404);
    assert_eq!(r.header("content-type"), XML);
    assert_eq!(
        r.body,
        xml_message(
            "No route found for \"GET http://127.0.0.1/no-such-path\" (from \"http://example.com/a\")"
        )
    );

    // A route access denial: the access result's reason.
    for (format, content_type, body) in [
        (
            "json",
            "application/json",
            format!(
                "{{\"message\":\"{}\"}}",
                hex(r#"The 'access administration pages' permission is required."#)
            ),
        ),
        (
            "xml",
            XML,
            xml_message("The 'access administration pages' permission is required."),
        ),
    ] {
        let r = send(&app, "GET", &format!("/admin?_format={format}"), None).await;
        assert_eq!(r.status, 403, "{format}: {}", r.body);
        assert_eq!(r.header("content-type"), content_type);
        assert_eq!(r.body, body);
        assert_eq!(r.header("x-drupal-dynamic-cache"), "UNCACHEABLE (403)");
        assert_eq!(r.header("x-drupal-cache"), "MISS");
    }

    // The parameter converter's 404 of the HTML route (xml is no REST
    // format here).
    let r = send(&app, "GET", "/node/999?_format=xml", None).await;
    assert_eq!(r.status, 404, "{}", r.body);
    assert_eq!(
        r.body,
        xml_message(
            "The \"node\" parameter was not converted for the path \"/node/{node}\" (route name: \"entity.node.canonical\")"
        )
    );
    assert_eq!(r.header("x-drupal-cache"), "UNCACHEABLE (no cacheability)");

    // MainContentViewSubscriber: the node page's render array in xml (GET)
    // and json (POST).
    let message =
        "A route that returns a rendered array as its response only supports the HTML format.";
    let r = send(&app, "GET", &format!("/node/{nid}?_format=xml"), None).await;
    assert_eq!(r.status, 406, "{}", r.body);
    assert_eq!(r.body, xml_message(message));
    assert_eq!(
        r.header("x-drupal-dynamic-cache"),
        "UNCACHEABLE (no cacheability)"
    );
    assert_eq!(r.header("x-drupal-cache"), "UNCACHEABLE (no cacheability)");
    let r = send(&app, "POST", &format!("/node/{nid}?_format=json"), None).await;
    assert_eq!(r.status, 406, "{}", r.body);
    assert_eq!(
        r.body,
        format!("{{\"message\":\"{message}\"}}"),
        "POST json"
    );
    assert_eq!(r.header("x-drupal-dynamic-cache"), "");

    // FinalExceptionSubscriber::on4xx(): a format without an encoder.
    let r = send(&app, "GET", "/user/login?_format=hal_json", None).await;
    assert_eq!(r.status, 406, "{}", r.body);
    assert_eq!(r.header("content-type"), "text/plain; charset=utf-8");
    assert_eq!(r.body, message);

    // The router's 405 with `Allow`.
    let r = send(&app, "PUT", "/user/login?_format=json", None).await;
    assert_eq!(r.status, 405, "{}", r.body);
    assert_eq!(r.header("allow"), "GET, POST, HEAD");
    assert_eq!(
        r.body,
        format!(
            "{{\"message\":\"{}\"}}",
            hex(
                r#"No route found for "PUT http:\/\/127.0.0.1\/user\/login": Method Not Allowed (Allow: GET, POST, HEAD)"#
            )
        )
    );

    // RequestFormatRouteFilter's 406: only the REST route takes DELETE.
    let r = send(&app, "DELETE", &format!("/node/{nid}?_format=xml"), None).await;
    assert_eq!(r.status, 406, "{}", r.body);
    assert_eq!(
        r.body,
        xml_message("No route found for the specified format. Supported formats: json.")
    );
    assert_eq!(
        r.header("link"),
        format!(
            "<http://127.0.0.1/node/{nid}?_format=json>; rel=\"alternate\"; type=\"application/json\""
        )
    );

    // Unchanged: the REST resource and the HTML 404 page.
    let r = send(&app, "GET", &format!("/node/{nid}?_format=json"), None).await;
    assert_eq!(r.status, 200, "{}", r.body);
    assert_eq!(r.header("content-type"), "application/json");
    let r = send(&app, "GET", "/no-such-path", None).await;
    assert_eq!(r.status, 404);
    assert!(r.header("content-type").starts_with("text/html"));

    let _ = std::fs::remove_dir_all(&dir);
}

/// The server's worker stack.
#[test]
fn format_exceptions() {
    std::thread::Builder::new()
        .stack_size(16 * 1024 * 1024)
        .spawn(|| {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(run());
        })
        .unwrap()
        .join()
        .unwrap();
}
