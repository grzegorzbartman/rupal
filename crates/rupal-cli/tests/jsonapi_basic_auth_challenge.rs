//! basic_auth's challenge of JSON:API's own access denials on a Rupal site (`standard` on SQLite, then `rupal
//! pm:install jsonapi basic_auth serialization`), served in process.
//!
//! PHP's `AuthenticationSubscriber::onExceptionSendChallenge()` turns every
//! `AccessDeniedHttpException` of a request that no authentication provider
//! applies to into `BasicAuth::challengeException()`'s 401 when the route
//! accepts basic_auth (JSON:API routes accept every provider): the entity
//! access denial of an individual resource, the access check of a resource
//! version, the relationship route access check and a filter on a field the
//! user may not filter by. The 401 is a JSON:API error document with
//! `WWW-Authenticate: Basic realm="<site name>"`; on a `GET` it is cacheable
//! (page cache `MISS`, then `HIT`; the dynamic page cache serves it to a
//! request with a wrong password), and it depends on `system.site` (a new
//! site name gives a new realm). A request with valid credentials gets the
//! resource.
//!
//! The same site also proves an invalid
//! `page[offset]` (negative, or without a leading number) is a 400 JSON:API
//! error document with `source.parameter` (`offset_errors()`).
//!
//! No Drupal file is read. The PHP parity of the same requests is the end of
//! `parity/jsonapi/rest.jsonl` and the read set `parity/jsonapi/requests.txt`
//! on the REST dump (docs/guides/modules/jsonapi.md).

// Integration test helpers may unwrap and panic.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use axum::body::Body;
use axum::http::{Request, header};
use rupal_database::{Connection, ConnectionOptions};
use rupal_entity::save::SaveContext;
use rupal_entity::sql::SqlContentEntityStorage;
use rupal_php_compat::Value;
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

fn install() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rupal-ja-401-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for d in ["files", "private", "tmp"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    std::fs::write(
        dir.join("settings.toml"),
        format!(
            "hash_salt = \"rupal-ja-401-salt-0123456789abcdef\"\n\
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
        &["pm:install", "jsonapi", "basic_auth", "serialization", "-y"],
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

/// A `GET` as `user` (`name:password`; empty: no credentials).
async fn get(app: &axum::Router, uri: &str, user: &str) -> Response {
    let mut req = Request::builder()
        .method("GET")
        .uri(uri)
        .header(header::HOST, "127.0.0.1");
    if !user.is_empty() {
        req = req.header(
            header::AUTHORIZATION,
            format!("Basic {}", base64(user.as_bytes())),
        );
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

/// A page node with `revisions` revisions; returns its UUID and its first
/// revision ID.
async fn create_node(
    conn: &Connection,
    title: &str,
    status: i64,
    revisions: usize,
) -> (String, i64) {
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
        ("status".to_owned(), Value::Int(status)),
    ];
    let mut entity = storage.create(&values, &ctx).await.unwrap();
    let nid = storage.save(&mut entity, &ctx).await.unwrap();
    for _ in 1..revisions {
        entity.set_new_revision(true);
        storage.save(&mut entity, &ctx).await.unwrap();
    }
    let rows = conn
        .fetch_all(
            &format!("SELECT n.uuid, MIN(r.vid) FROM node n JOIN node_revision r ON r.nid = n.nid WHERE n.nid = {nid} GROUP BY n.uuid"),
            &rupal_database::Args::default(),
        )
        .await
        .unwrap();
    let cols = rows[0].columns();
    (
        cols[0].1.to_php_string().unwrap(),
        cols[1].1.to_php_string().unwrap().parse().unwrap(),
    )
}

/// PHP's 401 document of `HttpExceptionNormalizer` (`/` escaped like
/// `json_encode()`).
fn challenge_body(uri: &str) -> String {
    let body = format!(
        "{{\"jsonapi\":{{\"version\":\"1.1\",\"meta\":{{\"links\":{{\"self\":{{\"href\":\"https://jsonapi.org/format/1.1/\"}}}}}}}},\
         \"errors\":[{{\"title\":\"Unauthorized\",\"status\":\"401\",\"detail\":\"No authentication credentials provided.\",\
         \"links\":{{\"via\":{{\"href\":\"http://127.0.0.1{uri}\"}},\
         \"info\":{{\"href\":\"https://www.w3.org/Protocols/rfc2616/rfc2616-sec10.html#sec10.4.2\"}}}}}}]}}"
    );
    body.replace('/', &format!("{}/", char::from(92u8)))
}

fn assert_challenge(r: &Response, uri: &str, realm: &str) {
    assert_eq!(r.status, 401, "{uri}: {}", r.body);
    assert_eq!(
        r.header("www-authenticate"),
        format!("Basic realm=\"{realm}\""),
        "{uri}"
    );
    assert_eq!(
        r.header("content-type"),
        "application/vnd.api+json",
        "{uri}"
    );
    assert_eq!(r.body, challenge_body(uri), "{uri}");
}

async fn run() {
    let dir = install();
    let conn = connect(&dir).await;
    let (unpublished, _) = create_node(&conn, "Hidden page", 0, 1).await;
    let (published, vid) = create_node(&conn, "Public page", 1, 2).await;
    let app = boot(&dir, &conn).await;

    // The entity access denial of an individual resource: a cacheable 401.
    let uri = format!("/jsonapi/node/page/{unpublished}");
    let r = get(&app, &uri, "").await;
    assert_challenge(&r, &uri, "Rupal");
    assert_eq!(r.header("x-drupal-cache"), "MISS");
    assert_eq!(r.header("x-drupal-dynamic-cache"), "MISS");
    assert_eq!(
        r.header("cache-control"),
        "must-revalidate, no-cache, private"
    );
    let r = get(&app, &uri, "").await;
    assert_challenge(&r, &uri, "Rupal");
    assert_eq!(r.header("x-drupal-cache"), "HIT");
    // A wrong password: basic_auth applies, the user is anonymous, and the
    // dynamic page cache has the 401 (PHP too).
    let r = get(&app, &uri, "admin:wrong").await;
    assert_challenge(&r, &uri, "Rupal");
    assert_eq!(r.header("x-drupal-cache"), "UNCACHEABLE (request policy)");
    assert_eq!(r.header("x-drupal-dynamic-cache"), "HIT");
    // Valid credentials get the resource.
    let r = get(&app, &uri, "admin:admin").await;
    assert_eq!(r.status, 200, "{}", r.body);
    assert!(r.body.contains("Hidden page"), "{}", r.body);

    // The relationship route access check (a routing exception).
    let uri = format!("/jsonapi/node/page/{unpublished}/relationships/uid");
    let r = get(&app, &uri, "").await;
    assert_challenge(&r, &uri, "Rupal");
    assert_eq!(r.header("x-drupal-dynamic-cache"), "UNCACHEABLE (401)");

    // A filter on a field the user may not filter by.
    let uri = "/jsonapi/user/user?filter%5Bmail%5D=x";
    let r = get(&app, uri, "").await;
    assert_challenge(&r, uri, "Rupal");

    // The access check of a resource version (not the default revision).
    let uri = format!("/jsonapi/node/page/{published}?resourceVersion=id%3A{vid}");
    let r = get(&app, &uri, "").await;
    assert_challenge(&r, &uri, "Rupal");
    // ... the published node itself stays readable.
    let r = get(&app, &format!("/jsonapi/node/page/{published}"), "").await;
    assert_eq!(r.status, 200, "{}", r.body);

    // The realm is the site name and the 401 depends on `system.site`.
    let storage = rupal_config::DatabaseStorage::cached(&conn);
    let Some(Value::Array(mut site)) = storage.read("", "system.site").await.unwrap() else {
        panic!("system.site");
    };
    site.insert("name", Value::str("Other site"));
    storage
        .write("", "system.site", &Value::Array(site))
        .await
        .unwrap();
    rupal_cache::invalidate_tags_now(&conn, &["config:system.site".to_owned()])
        .await
        .unwrap();
    let uri = format!("/jsonapi/node/page/{unpublished}");
    let r = get(&app, &uri, "").await;
    assert_challenge(&r, &uri, "Other site");
    assert_eq!(r.header("x-drupal-cache"), "MISS");

    offset_errors(&app, &published).await;

    let _ = std::fs::remove_dir_all(&dir);
}

/// an invalid `page[offset]` of a collection
/// is a 400 JSON:API error document with `source.parameter` (PHP: a 500
/// with the SQL text of the failed query, or a `TypeError`), not Rupal's
/// former 501. A numeric non-integer, an empty offset and an individual
/// resource keep their answers.
async fn offset_errors(app: &axum::Router, published: &str) {
    let bs = char::from(92u8);
    for (raw, encoded) in [
        ("-1", "-1"),
        ("-20", "-20"),
        ("abc", "abc"),
        ("-1.5", "-1.5"),
        ("x1", "x1"),
    ] {
        let uri = format!("/jsonapi/node/page?page%5Boffset%5D={encoded}");
        for user in ["", "admin:admin"] {
            let r = get(app, &uri, user).await;
            assert_eq!(r.status, 400, "{raw} {user}: {}", r.body);
            assert_eq!(
                r.header("content-type"),
                "application/vnd.api+json",
                "{raw}"
            );
            assert!(r.header("x-rupal-not-implemented").is_empty(), "{raw}");
            let body = format!(
                "{{\"jsonapi\":{{\"version\":\"1.1\",\"meta\":{{\"links\":{{\"self\":{{\"href\":\"https://jsonapi.org/format/1.1/\"}}}}}}}},\
                 \"errors\":[{{\"title\":\"Bad Request\",\"status\":\"400\",\
                 \"detail\":\"The page[offset] parameter needs to be a non-negative integer.\",\
                 \"links\":{{\"via\":{{\"href\":\"http://127.0.0.1{uri}\"}},\
                 \"info\":{{\"href\":\"https://www.w3.org/Protocols/rfc2616/rfc2616-sec10.html#sec10.4.1\"}}}},\
                 \"source\":{{\"parameter\":\"page\"}}}}]}}"
            )
            .replace('/', &format!("{bs}/"));
            assert_eq!(r.body, body, "{raw} {user}");
        }
    }
    // Valid offsets: an integer, an empty value, leading-numeric strings
    // (PHP's `(int)`).
    for encoded in ["0", "1", "", "0.5", "-0.5", "1x"] {
        let uri = format!("/jsonapi/node/page?page%5Boffset%5D={encoded}");
        let r = get(app, &uri, "").await;
        assert_eq!(r.status, 200, "{encoded}: {}", r.body);
    }
    // An individual resource and its relationship ignore `page` (PHP
    // 12.0.0-rc1 answers 200 for these on the read set's site).
    for q in [
        "page%5Boffset%5D=-1",
        "page%5Boffset%5D=abc",
        "page%5Blimit%5D=0",
    ] {
        for path in [
            format!("/jsonapi/node/page/{published}?{q}"),
            format!("/jsonapi/node/page/{published}/relationships/uid?{q}"),
        ] {
            let r = get(app, &path, "").await;
            assert_eq!(r.status, 200, "{path}: {}", r.body);
        }
    }
}

#[test]
fn jsonapi_access_denials_challenge_anonymous_requests() {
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
