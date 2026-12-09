//! REST's `xml` format and `PUT` on a
//! Rupal site (`standard` on SQLite, then `rupal pm:install rest basic_auth
//! serialization`, `rest.resource.entity.node` with GET, POST, PATCH and
//! DELETE in `json` and `xml`), served in process with HTTP Basic
//! credentials:
//!
//! - `GET /node/1?_format=xml`: Symfony's `XmlEncoder` output of the same
//!   normalization as `json` (`text/xml; charset=utf-8`, CDATA for markup),
//!   one dynamic page cache item per format;
//! - `POST`/`PATCH` with an `xml` body (`<type>page</type>`, `<item
//!   key="0">` items) and their rows; a `json` body answered in `xml`;
//! - the errors in `xml`: libxml2's messages (400), the denormalizer's (422),
//!   validation (422), 404, basic_auth's 401, 415;
//! - `DELETE ?_format=xml` (204);
//! - `PUT`: the router's 405 with `Allow` (Drupal's `EntityResource` has no
//!   `put()`), in `xml` and `json`.
//!
//! No Drupal file is read. The PHP parity of the same requests is
//! `parity/jsonapi/rest-xml.jsonl` (scratch site, docs/guides/modules/rest.md).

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

/// Installs `standard` with rest, basic_auth and serialization.
fn install() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rupal-rest-xml-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for d in ["files", "private", "tmp"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    std::fs::write(
        dir.join("settings.toml"),
        format!(
            "hash_salt = \"rupal-rest-xml-salt-0123456789abcdef\"\n\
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
    rupal(
        &dir,
        &["pm:install", "rest", "basic_auth", "serialization", "-y"],
    );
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

fn base64(input: &[u8]) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in input.chunks(3) {
        let b = [
            chunk[0],
            chunk.get(1).copied().unwrap_or(0),
            chunk.get(2).copied().unwrap_or(0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(T[((n >> (18 - 6 * i)) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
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

/// A request as `user` (`name:password`, empty: anonymous).
async fn send(
    app: &axum::Router,
    method: &str,
    uri: &str,
    user: &str,
    content_type: Option<&str>,
    body: &str,
) -> Response {
    let mut req = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::HOST, "127.0.0.1");
    if !user.is_empty() {
        req = req.header(
            header::AUTHORIZATION,
            format!("Basic {}", base64(user.as_bytes())),
        );
    }
    if let Some(c) = content_type {
        req = req.header(header::CONTENT_TYPE, c);
    }
    let r = app
        .clone()
        .oneshot(req.body(Body::from(body.to_owned())).unwrap())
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

/// An `xml` error document of serialization's exception subscriber.
fn xml_message(message: &str) -> String {
    if message.contains(['<', '>', '&']) {
        format!("{DECL}<response><message><![CDATA[{message}]]></message></response>\n")
    } else {
        format!("{DECL}<response><message>{message}</message></response>\n")
    }
}

async fn rows(conn: &Connection, sql: &str) -> Vec<String> {
    conn.fetch_all(sql, &rupal_database::Args::default())
        .await
        .unwrap()
        .iter()
        .map(|r| {
            r.columns()
                .iter()
                .map(|(_, v)| v.to_php_string().unwrap_or_else(|| "NULL".into()))
                .collect::<Vec<_>>()
                .join("|")
        })
        .collect()
}

async fn create_node(conn: &Connection, title: &str, status: bool) -> i64 {
    let t = rupal_entity::entity_type::entity_type("node").unwrap();
    let storage = SqlContentEntityStorage::new(conn, t).await.unwrap();
    let time = rupal_kernel::ManualTime::new(1_767_225_600);
    let ctx = SaveContext {
        time: &time,
        current_user: 1,
        default_langcode: "en",
    };
    let mut body = PhpArray::new();
    body.insert("value", Value::str("<p>Hello & welcome</p>"));
    body.insert("format", Value::str("basic_html"));
    let mut items = PhpArray::new();
    items.push(Value::Array(body));
    let values = vec![
        ("type".to_owned(), Value::str("page")),
        ("title".to_owned(), Value::str(title)),
        ("uid".to_owned(), Value::Int(1)),
        ("status".to_owned(), Value::Int(i64::from(status))),
        ("body".to_owned(), Value::Array(items)),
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

/// `rest.resource.entity.node`: GET, POST, PATCH, DELETE in json and xml.
async fn configure(conn: &Connection) {
    let mut configuration = PhpArray::new();
    configuration.insert("methods", list(&["GET", "POST", "PATCH", "DELETE"]));
    configuration.insert("formats", list(&["json", "xml"]));
    configuration.insert("authentication", list(&["basic_auth", "cookie"]));
    let mut deps = PhpArray::new();
    deps.insert(
        "module",
        list(&["basic_auth", "node", "serialization", "user"]),
    );
    let mut rest = PhpArray::new();
    rest.insert("uuid", Value::str("0c000000-0000-4000-8000-0000000000ab"));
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

#[tokio::test(flavor = "multi_thread")]
async fn rest_xml_and_put() {
    let dir = install();
    let conn = connect(&dir).await;
    configure(&conn).await;
    let first = create_node(&conn, "First article", true).await;
    let hidden = create_node(&conn, "Hidden", false).await;
    let app = boot(&dir, &conn).await;
    let admin = "admin:admin";

    // GET: the json normalization, encoded by Symfony's XmlEncoder.
    let json = send(
        &app,
        "GET",
        &format!("/node/{first}?_format=json"),
        admin,
        None,
        "",
    )
    .await;
    assert_eq!(json.status, 200, "{}", json.body);
    assert_eq!(json.header("content-type"), "application/json");
    let xml = send(
        &app,
        "GET",
        &format!("/node/{first}?_format=xml"),
        admin,
        None,
        "",
    )
    .await;
    assert_eq!(xml.status, 200, "{}", xml.body);
    assert_eq!(xml.header("content-type"), XML);
    let normalized = rupal_module_rest::normalize::json_to_php(
        &serde_json::from_str::<serde_json::Value>(&json.body).unwrap(),
    );
    assert_eq!(
        xml.body,
        rupal_module_serialization::xml::encode(&normalized).unwrap()
    );
    assert!(
        xml.body.starts_with(&format!(
            "{DECL}<response><nid><value>{first}</value></nid><uuid><value>"
        )),
        "{}",
        xml.body
    );
    for part in [
        "<title><value>First article</value></title>",
        "<status><value>1</value></status>",
        "<body><value><![CDATA[<p>Hello & welcome</p>]]></value><format>basic_html</format><processed><![CDATA[<p>Hello &amp; welcome</p>]]></processed></body>",
        "<revision_log/>",
        "<path><alias/><pid/><langcode>en</langcode></path>",
    ] {
        assert!(xml.body.contains(part), "{part}: {}", xml.body);
    }
    // One dynamic page cache item per format.
    let again = send(
        &app,
        "GET",
        &format!("/node/{first}?_format=json"),
        admin,
        None,
        "",
    )
    .await;
    assert_eq!(again.header("content-type"), "application/json");
    assert_eq!(again.body, json.body);
    let again = send(
        &app,
        "GET",
        &format!("/node/{first}?_format=xml"),
        admin,
        None,
        "",
    )
    .await;
    assert_eq!(again.header("content-type"), XML);
    assert_eq!(again.body, xml.body);

    // Errors in xml: the 404 of the parameter converter, basic_auth's 401.
    let r = send(&app, "GET", "/node/999?_format=xml", admin, None, "").await;
    assert_eq!(r.status, 404);
    assert_eq!(r.header("content-type"), XML);
    assert_eq!(
        r.body,
        xml_message(
            "The \"node\" parameter was not converted for the path \"/node/{node}\" (route name: \"rest.entity.node.GET\")"
        )
    );
    let r = send(
        &app,
        "GET",
        &format!("/node/{hidden}?_format=xml"),
        "",
        None,
        "",
    )
    .await;
    assert_eq!(r.status, 401);
    assert_eq!(r.header("www-authenticate"), "Basic realm=\"Rupal\"");
    assert_eq!(
        r.body,
        xml_message("No authentication credentials provided.")
    );

    // POST with an xml body: a scalar bundle, single-value items.
    let r = send(
        &app,
        "POST",
        "/node?_format=xml",
        admin,
        Some("text/xml"),
        "<?xml version=\"1.0\"?><response><type>page</type><title><value>XML created</value></title></response>",
    )
    .await;
    assert_eq!(r.status, 201, "{}", r.body);
    assert_eq!(r.header("content-type"), XML);
    let created = hidden + 1;
    assert_eq!(
        r.header("location"),
        format!("http://127.0.0.1/node/{created}")
    );
    assert!(
        r.body.contains("<title><value>XML created</value></title>"),
        "{}",
        r.body
    );
    assert!(r.body.contains("<body/>"), "{}", r.body);
    assert_eq!(
        rows(
            &conn,
            &format!("SELECT type, title, status FROM node_field_data WHERE nid = {created}")
        )
        .await,
        vec!["page|XML created|1".to_owned()]
    );
    // `<item key="0">` items (the `@key` attribute is no property); a json
    // response.
    let r = send(
        &app,
        "POST",
        "/node?_format=json",
        admin,
        Some("application/xml"),
        "<response><type><item key=\"0\"><target_id>page</target_id></item></type><title><item key=\"0\"><value>XML items</value></item></title><body><item key=\"0\"><value>&lt;p&gt;B&lt;/p&gt;</value><format>basic_html</format></item></body></response>",
    )
    .await;
    assert_eq!(r.status, 201, "{}", r.body);
    assert_eq!(r.header("content-type"), "application/json");
    let items = created + 1;
    assert_eq!(
        rows(
            &conn,
            &format!("SELECT body_value, body_format FROM node__body WHERE entity_id = {items}")
        )
        .await,
        vec!["<p>B</p>|basic_html".to_owned()]
    );

    // Decoding errors (400, libxml2's last error) and denormalization (422).
    for (body, status, message) in [
        (
            "<response><type>page</type><title><value>X</title></response>",
            400,
            "Premature end of data in tag response line 1\n",
        ),
        ("not xml", 400, "Start tag expected, '<' not found\n"),
        ("   ", 400, "Invalid XML data, it cannot be empty."),
        (
            "<!DOCTYPE r><r><type>page</type></r>",
            400,
            "Document types are not allowed.",
        ),
        (
            "<response><type>page</type></response><x/>",
            400,
            "Extra content at the end of the document\n",
        ),
        (
            "<response><type><target_id>page</target_id></type><title><value>X</value></title></response>",
            422,
            "Could not determine entity type bundle: \"type\" field is missing.",
        ),
        (
            "<response><type>page</type><title>T</title></response>",
            422,
            "Field values for \"title\" must use an array structure",
        ),
        (
            "<response><type>page</type><title></title></response>",
            422,
            "Unprocessable Entity: validation failed.\ntitle: This value should not be null.\n",
        ),
    ] {
        let r = send(
            &app,
            "POST",
            "/node?_format=xml",
            admin,
            Some("text/xml"),
            body,
        )
        .await;
        assert_eq!(r.status, status, "{body}: {}", r.body);
        assert_eq!(r.header("content-type"), XML, "{body}");
        assert_eq!(r.body, xml_message(message), "{body}");
    }
    assert!(xml.body.ends_with("</response>\n"), "{}", xml.body);
    // An unknown field: `$entity->get()`'s exception is no HTTP exception.
    let r = send(
        &app,
        "POST",
        "/node?_format=xml",
        admin,
        Some("text/xml"),
        "<response><type>page</type><title><value>x</value></title><nope>1</nope></response>",
    )
    .await;
    assert_eq!(r.status, 500);
    assert_eq!(r.header("content-type"), "text/plain; charset=utf-8");
    assert_eq!(
        r.body,
        "The website encountered an unexpected error. Try again later."
    );
    // ContentTypeHeaderMatcher (the site's front page view also answers
    // POST on `/node`: a PATCH has only the REST route left).
    let r = send(
        &app,
        "PATCH",
        &format!("/node/{first}?_format=xml"),
        admin,
        Some("text/plain"),
        "x",
    )
    .await;
    assert_eq!(r.status, 415, "{:?} {}", r.headers, r.body);
    assert_eq!(r.header("content-type"), XML);
    assert_eq!(
        r.body,
        xml_message("No route found that matches \"Content-Type: text/plain\"")
    );
    assert_eq!(
        rows(&conn, "SELECT COUNT(*) FROM node").await,
        vec!["4".to_owned()]
    );

    // PATCH with an xml body.
    let r = send(
        &app,
        "PATCH",
        &format!("/node/{created}?_format=xml"),
        admin,
        Some("text/xml"),
        "<response><type>page</type><title><item key=\"0\"><value>Patched XML</value></item></title></response>",
    )
    .await;
    assert_eq!(r.status, 200, "{}", r.body);
    assert!(
        r.body.contains("<title><value>Patched XML</value></title>"),
        "{}",
        r.body
    );
    assert_eq!(
        rows(
            &conn,
            &format!("SELECT title FROM node_field_data WHERE nid = {created}")
        )
        .await,
        vec!["Patched XML".to_owned()]
    );
    // The GET document's `<body>` is three items (value, format, processed).
    let r = send(
        &app,
        "PATCH",
        &format!("/node/{created}?_format=xml"),
        admin,
        Some("text/xml"),
        "<response><type>page</type><body><value>&lt;p&gt;one&lt;/p&gt;</value><format>basic_html</format></body></response>",
    )
    .await;
    assert_eq!(r.status, 422, "{}", r.body);
    assert_eq!(
        r.body,
        xml_message(
            "Unprocessable Entity: validation failed.\nbody: Body: this field cannot hold more than 1 values.\n"
        )
    );

    // PUT: no route of the method (EntityResource has no put()): the
    // router's 405 in the request format.
    let r = send(
        &app,
        "PUT",
        &format!("/node/{first}?_format=xml"),
        admin,
        Some("text/xml"),
        "<response/>",
    )
    .await;
    assert_eq!(r.status, 405, "{}", r.body);
    assert_eq!(r.header("content-type"), XML);
    let allow = r.header("allow").to_owned();
    assert!(allow.contains("PATCH") && !allow.contains("PUT"), "{allow}");
    assert_eq!(
        r.body,
        xml_message(&format!(
            "No route found for \"PUT http://127.0.0.1/node/{first}\": Method Not Allowed (Allow: {allow})"
        ))
    );
    let r = send(
        &app,
        "PUT",
        "/node?_format=json",
        admin,
        Some("application/json"),
        "{}",
    )
    .await;
    assert_eq!(r.status, 405, "{}", r.body);
    assert_eq!(r.header("content-type"), "application/json");
    // The REST route's POST, then the front page view's GET and POST.
    assert_eq!(r.header("allow"), "POST, GET, HEAD");
    assert_eq!(
        r.body,
        "{\"message\":\"No route found for \\u0022PUT http:\\/\\/127.0.0.1\\/node\\u0022: Method Not Allowed (Allow: POST, GET, HEAD)\"}"
    );

    // DELETE with `_format=xml`: 204 without a body.
    let r = send(
        &app,
        "DELETE",
        &format!("/node/{created}?_format=xml"),
        admin,
        None,
        "",
    )
    .await;
    assert_eq!(r.status, 204, "{}", r.body);
    assert_eq!(r.body, "");
    assert_eq!(r.header("content-type"), "");
    assert_eq!(
        rows(
            &conn,
            &format!("SELECT COUNT(*) FROM node WHERE nid = {created}")
        )
        .await,
        vec!["0".to_owned()]
    );
    let _ = std::fs::remove_dir_all(&dir);
}
