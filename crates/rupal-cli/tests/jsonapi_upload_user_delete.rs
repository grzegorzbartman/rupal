//! JSON:API file uploads and the API DELETE of a user on a Rupal site (`standard`
//! on SQLite, then `rupal pm:install jsonapi basic_auth rest`), served in
//! process with HTTP Basic credentials:
//!
//! - `POST /jsonapi/node/article/field_image` (new resource): the 201
//!   document, the `file_managed` row (temporary), the file on disk; a
//!   second upload of the same name is renamed (`pixel_0.png`);
//! - the errors of PHP's `FileUpload` with PHP's statuses and messages:
//!   the missing and broken `Content-Disposition` header (400), a bad
//!   extension, a file over the field's `max_filesize`, a file that is not an
//!   image (422), an unknown field (404), a field that does not reference
//!   files (PHP's 500), a user without create access (403) and anonymous
//!   (basic_auth's 401);
//! - `POST /jsonapi/node/article/{uuid}/field_image` (existing resource): the
//!   200 related document, the node's field row with the image size, the
//!   permanent file and its `file_usage` row; the update access (403);
//! - `DELETE /jsonapi/user/user/{uuid}` with each `user.settings:
//!   cancel_method` (block, block and unpublish, reassign, delete) and its
//!   rows, the 403 without permission;
//! - `DELETE /user/{id}?_format=json` (REST: `$entity->delete()`, the user's
//!   nodes go too) and its `rest` log entry.
//!
//! No Drupal file is read. The PHP parity of the same requests is
//! `parity/jsonapi/uploads.jsonl` (scratch site, docs/guides/modules/jsonapi.md).

// Integration test helpers may unwrap and panic.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use axum::body::Body;
use axum::http::{Request, header};
use rupal_database::{Connection, ConnectionOptions};
use rupal_entity::save::SaveContext;
use rupal_entity::sql::SqlContentEntityStorage;
use rupal_php_compat::{PhpArray, Value};
use serde_json::Value as Json;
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

/// A 1x1 PNG.
const PIXEL: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4,
    0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78, 0xda, 0x63, 0x64, 0x60, 0xf8, 0x5f,
    0x0f, 0x00, 0x02, 0x87, 0x01, 0x80, 0xeb, 0x47, 0xba, 0x92, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45,
    0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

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

/// Installs `standard` with jsonapi, basic_auth and rest.
fn install(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rupal-jsonapi-up-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for d in ["files", "private", "tmp"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    std::fs::write(
        dir.join("settings.toml"),
        format!(
            "hash_salt = \"rupal-jsonapi-upload-salt-0123456789abcdef\"\n\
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
    rupal(&dir, &["pm:install", "jsonapi", "basic_auth", "rest", "-y"]);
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
    content_type: String,
    body: String,
}

impl Response {
    fn json(&self) -> Json {
        serde_json::from_str(&self.body).unwrap_or_else(|e| panic!("{e}: {}", self.body))
    }

    /// The first error's `detail`.
    fn detail(&self) -> String {
        self.json()["errors"][0]["detail"]
            .as_str()
            .unwrap_or_default()
            .to_owned()
    }
}

/// A request as `user` (`name:password`, empty: anonymous).
async fn send(
    app: &axum::Router,
    method: &str,
    uri: &str,
    user: &str,
    headers: &[(&str, &str)],
    body: &[u8],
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
    for (k, v) in headers {
        req = req.header(*k, *v);
    }
    let r = app
        .clone()
        .oneshot(req.body(Body::from(body.to_vec())).unwrap())
        .await
        .unwrap();
    let status = r.status().as_u16();
    let content_type = r
        .headers()
        .get(header::CONTENT_TYPE)
        .map(|v| v.to_str().unwrap().to_owned())
        .unwrap_or_default();
    let body = axum::body::to_bytes(r.into_body(), usize::MAX)
        .await
        .unwrap();
    Response {
        status,
        content_type,
        body: String::from_utf8_lossy(&body).into_owned(),
    }
}

/// An upload of `bytes` named `filename` (`None`: no header).
async fn upload(
    app: &axum::Router,
    uri: &str,
    user: &str,
    disposition: Option<&str>,
    bytes: &[u8],
) -> Response {
    let mut headers = vec![("content-type", "application/octet-stream")];
    if let Some(d) = disposition {
        headers.push(("content-disposition", d));
    }
    send(app, "POST", uri, user, &headers, bytes).await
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

async fn create(conn: &Connection, entity_type: &str, values: &[(&str, Value)]) -> i64 {
    let t = rupal_entity::entity_type::entity_type(entity_type).unwrap();
    let storage = SqlContentEntityStorage::new(conn, t).await.unwrap();
    let time = rupal_kernel::ManualTime::new(1_767_225_600);
    let ctx = SaveContext {
        time: &time,
        current_user: 1,
        default_langcode: "en",
    };
    let values: Vec<(String, Value)> = values
        .iter()
        .map(|(k, v)| ((*k).to_owned(), v.clone()))
        .collect();
    let mut entity = storage.create(&values, &ctx).await.unwrap();
    storage.save(&mut entity, &ctx).await.unwrap()
}

/// A user `name` (password `name`) with an article, optionally with a role.
async fn user_with_article(conn: &Connection, name: &str, role: Option<&str>) -> (i64, i64) {
    let uid = create(
        conn,
        "user",
        &[
            ("name", Value::str(name)),
            ("mail", Value::str(&format!("{name}@example.com"))),
            // A hash (the storage keeps `pass` as given): bcrypt, cost 4.
            (
                "pass",
                Value::str(
                    &rupal_password::password_hash(
                        name.as_bytes(),
                        rupal_password::Algorithm::Bcrypt,
                        &rupal_password::PasswordOptions {
                            cost: Some(4),
                            ..Default::default()
                        },
                    )
                    .unwrap(),
                ),
            ),
            ("status", Value::Int(1)),
        ],
    )
    .await;
    if let Some(role) = role {
        conn.query(
            "INSERT INTO {user__roles} ([bundle], [deleted], [entity_id], [revision_id], [langcode], [delta], [roles_target_id]) VALUES ('user', 0, :uid, :uid, 'en', 0, :role)",
            &rupal_database::args![":uid" => uid, ":role" => role.to_owned()],
        )
        .await
        .unwrap();
    }
    let nid = create(
        conn,
        "node",
        &[
            ("type", Value::str("article")),
            ("title", Value::str(&format!("{name} article"))),
            ("uid", Value::Int(uid)),
            ("status", Value::Int(1)),
        ],
    )
    .await;
    (uid, nid)
}

async fn uuid_of(conn: &Connection, table: &str, key: &str, id: i64) -> String {
    rows(
        conn,
        &format!("SELECT uuid FROM {table} WHERE {key} = {id}"),
    )
    .await
    .remove(0)
}

async fn write_config(conn: &Connection, name: &str, data: PhpArray) {
    rupal_config::DatabaseStorage::cached(conn)
        .write("", name, &Value::Array(data))
        .await
        .unwrap();
    rupal_cache::invalidate_tags_now(conn, &[format!("config:{name}")])
        .await
        .unwrap();
}

async fn read_config(conn: &Connection, name: &str) -> PhpArray {
    match rupal_config::DatabaseStorage::cached(conn)
        .read("", name)
        .await
        .unwrap()
    {
        Some(Value::Array(a)) => a,
        other => panic!("{name}: {other:?}"),
    }
}

fn list(items: &[&str]) -> Value {
    let mut a = PhpArray::new();
    for i in items {
        a.push(Value::str(i));
    }
    Value::Array(a)
}

/// The site config of the test: writes on, the article permissions of the
/// `writer` role, `field_image` at most 1 KB on the second article field,
/// and REST's user resource (GET, DELETE).
async fn configure(conn: &Connection) {
    let mut jsonapi = read_config(conn, "jsonapi.settings").await;
    jsonapi.insert("read_only", Value::Bool(false));
    write_config(conn, "jsonapi.settings", jsonapi).await;

    let mut role = read_config(conn, "user.role.authenticated").await;
    role.insert("id", Value::str("writer"));
    role.insert("label", Value::str("Writer"));
    role.insert("uuid", Value::str("0c000000-0000-4000-8000-000000000002"));
    role.insert("weight", Value::Int(5));
    role.insert(
        "permissions",
        list(&[
            "access content",
            "create article content",
            "edit own article content",
        ]),
    );
    write_config(conn, "user.role.writer", role).await;

    let mut configuration = PhpArray::new();
    configuration.insert("methods", list(&["GET", "DELETE"]));
    configuration.insert("formats", list(&["json"]));
    configuration.insert("authentication", list(&["basic_auth", "cookie"]));
    let mut deps = PhpArray::new();
    deps.insert("module", list(&["basic_auth", "serialization", "user"]));
    let mut rest = PhpArray::new();
    rest.insert("uuid", Value::str("0c000000-0000-4000-8000-0000000000aa"));
    rest.insert("langcode", Value::str("en"));
    rest.insert("status", Value::Bool(true));
    rest.insert("dependencies", Value::Array(deps));
    rest.insert("id", Value::str("entity.user"));
    rest.insert("plugin_id", Value::str("entity:user"));
    rest.insert("granularity", Value::str("resource"));
    rest.insert("configuration", Value::Array(configuration));
    write_config(conn, "rest.resource.entity.user", rest).await;
}

async fn set_cancel_method(conn: &Connection, method: &str) {
    let mut user = read_config(conn, "user.settings").await;
    user.insert("cancel_method", Value::str(method));
    write_config(conn, "user.settings", user).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn jsonapi_file_uploads() {
    let dir = install("upload");
    let conn = connect(&dir).await;
    configure(&conn).await;
    let (writer, writer_nid) = user_with_article(&conn, "writer", Some("writer")).await;
    let (_, admin_nid) = user_with_article(&conn, "alice", None).await;
    let app = boot(&dir, &conn).await;
    let new = "/jsonapi/node/article/field_image";
    let named = |n: &str| format!("file; filename=\"{n}\"");

    // New resource: 201, a temporary file of the writer, the file on disk.
    let r = upload(&app, new, "writer:writer", Some(&named("pixel.png")), PIXEL).await;
    assert_eq!(r.status, 201, "{}", r.body);
    assert_eq!(r.content_type, "application/vnd.api+json");
    let doc = r.json();
    let data = &doc["data"];
    assert_eq!(data["type"], "file--file");
    let attributes = &data["attributes"];
    assert_eq!(attributes["filename"], "pixel.png");
    assert_eq!(attributes["filemime"], "image/png");
    assert_eq!(attributes["filesize"], 70);
    assert_eq!(attributes["status"], false);
    let month = attributes["uri"]["value"].as_str().unwrap().to_owned();
    assert!(
        month.starts_with("public://articles/") && month.ends_with("/pixel.png"),
        "{month}"
    );
    assert_eq!(
        attributes["uri"]["url"].as_str().unwrap(),
        format!("/files/{}", month.trim_start_matches("public://"))
    );
    assert_eq!(
        data["relationships"]["uid"]["data"]["meta"]["drupal_internal__target_id"],
        writer
    );
    let uuid = data["id"].as_str().unwrap();
    assert_eq!(
        doc["links"]["self"]["href"].as_str().unwrap(),
        format!("http://127.0.0.1/jsonapi/file/file/{uuid}")
    );
    let disk = dir
        .join("files")
        .join(month.trim_start_matches("public://"));
    assert_eq!(std::fs::read(&disk).unwrap(), PIXEL);
    assert_eq!(
        rows(
            &conn,
            "SELECT fid, uid, filename, filemime, filesize, status FROM file_managed ORDER BY fid"
        )
        .await,
        vec![format!("1|{writer}|pixel.png|image/png|70|0")]
    );
    // The same name again: `FileExists::Rename`.
    let r = upload(&app, new, "writer:writer", Some(&named("pixel.png")), PIXEL).await;
    assert_eq!(r.status, 201, "{}", r.body);
    assert_eq!(r.json()["data"]["attributes"]["filename"], "pixel_0.png");

    // ContentDispositionFilenameParser (400).
    let r = upload(&app, new, "writer:writer", None, PIXEL).await;
    assert_eq!(r.status, 400);
    assert_eq!(
        r.detail(),
        "\"Content-Disposition\" header is required. A file name in the format \"filename=FILENAME\" must be provided."
    );
    let r = upload(
        &app,
        new,
        "writer:writer",
        Some("file; name=\"a.png\""),
        PIXEL,
    )
    .await;
    assert_eq!(r.status, 400);
    assert!(r.detail().starts_with("No filename found"), "{}", r.body);
    let r = upload(
        &app,
        new,
        "writer:writer",
        Some("file; filename*=\"a.png\""),
        PIXEL,
    )
    .await;
    assert_eq!(r.status, 400);
    assert!(r.detail().starts_with("The extended \"filename*\" format"));
    // The validators (422): extension, image, size.
    let r = upload(&app, new, "writer:writer", Some(&named("notes.txt")), PIXEL).await;
    assert_eq!(r.status, 422, "{}", r.body);
    assert_eq!(
        r.detail(),
        "Unprocessable Entity: file validation failed.\nOnly files with the following extensions are allowed: png gif jpg jpeg webp."
    );
    let r = upload(
        &app,
        new,
        "writer:writer",
        Some(&named("fake.png")),
        b"not an image",
    )
    .await;
    assert_eq!(r.status, 422);
    assert_eq!(
        r.detail(),
        "Unprocessable Entity: file validation failed.\nThe image file is invalid or the image type is not allowed. Allowed types: png, jpeg, jpg, jpe, gif, webp, avif"
    );
    let mut image = read_config(&conn, "field.field.node.article.field_image").await;
    let Some(Value::Array(mut settings)) = image.get("settings").cloned() else {
        panic!("no settings");
    };
    settings.insert("max_filesize", Value::str("1 KB"));
    image.insert("settings", Value::Array(settings.clone()));
    write_config(&conn, "field.field.node.article.field_image", image.clone()).await;
    let mut big = PIXEL.to_vec();
    big.extend(std::iter::repeat_n(0u8, 2000));
    let r = upload(&app, new, "writer:writer", Some(&named("big.png")), &big).await;
    assert_eq!(r.status, 422);
    assert_eq!(
        r.detail(),
        "Unprocessable Entity: file validation failed.\nThe file is 2.02 KB exceeding the maximum file size of 1 KB."
    );
    settings.insert("max_filesize", Value::str(""));
    image.insert("settings", Value::Array(settings));
    write_config(&conn, "field.field.node.article.field_image", image).await;
    // The field (404, PHP's 500) and the access (403, 401).
    let r = upload(
        &app,
        "/jsonapi/node/article/field_nope",
        "writer:writer",
        Some(&named("a.png")),
        PIXEL,
    )
    .await;
    assert_eq!(
        (r.status, r.detail().as_str()),
        (404, "Field \"field_nope\" does not exist.")
    );
    let r = upload(
        &app,
        "/jsonapi/node/article/title",
        "writer:writer",
        Some(&named("a.png")),
        PIXEL,
    )
    .await;
    assert_eq!(
        (r.status, r.detail().as_str()),
        (
            500,
            "The file \"title\" is not a file field could not be accessed"
        )
    );
    let r = upload(&app, new, "alice:alice", Some(&named("a.png")), PIXEL).await;
    assert_eq!(
        (r.status, r.detail().as_str()),
        (
            403,
            "The current user is not permitted to upload a file for this field. "
        )
    );
    let r = upload(&app, new, "", Some(&named("a.png")), PIXEL).await;
    assert_eq!(r.status, 401, "{}", r.body);
    // Not `application/octet-stream`: the route's 415.
    let r = send(
        &app,
        "POST",
        new,
        "writer:writer",
        &[
            ("content-type", "application/json"),
            ("content-disposition", &named("a.png")),
        ],
        PIXEL,
    )
    .await;
    assert_eq!(r.status, 415, "{}", r.body);
    // Two files so far; the failed uploads left no row.
    assert_eq!(
        rows(&conn, "SELECT COUNT(*) FROM file_managed").await,
        vec!["2".to_owned()]
    );

    // Existing resource: the writer's own article.
    let node_uuid = uuid_of(&conn, "node", "nid", writer_nid).await;
    let existing = format!("/jsonapi/node/article/{node_uuid}/field_image");
    let r = upload(
        &app,
        &existing,
        "writer:writer",
        Some(&named("pixel.png")),
        PIXEL,
    )
    .await;
    assert_eq!(r.status, 200, "{}", r.body);
    let doc = r.json();
    assert_eq!(doc["data"]["attributes"]["filename"], "pixel_1.png");
    assert_eq!(doc["data"]["attributes"]["status"], true);
    assert_eq!(
        doc["links"]["self"]["href"].as_str().unwrap(),
        format!("http://127.0.0.1{existing}")
    );
    assert_eq!(
        rows(
            &conn,
            &format!("SELECT field_image_target_id, field_image_alt, field_image_width, field_image_height FROM node__field_image WHERE entity_id = {writer_nid}")
        )
        .await,
        vec!["3|NULL|1|1".to_owned()]
    );
    assert_eq!(
        rows(&conn, "SELECT fid, module, type, id, count FROM file_usage").await,
        vec![format!("3|file|node|{writer_nid}|1")]
    );
    assert_eq!(
        rows(&conn, "SELECT status FROM file_managed WHERE fid = 3").await,
        vec!["1".to_owned()]
    );
    // Somebody else's article: update access (403); an unknown UUID (404).
    let other = uuid_of(&conn, "node", "nid", admin_nid).await;
    let r = upload(
        &app,
        &format!("/jsonapi/node/article/{other}/field_image"),
        "writer:writer",
        Some(&named("pixel.png")),
        PIXEL,
    )
    .await;
    assert_eq!(
        (r.status, r.detail().as_str()),
        (
            403,
            "The current user is not permitted to upload a file for this field. The 'edit any article content' permission is required."
        )
    );
    let r = upload(
        &app,
        "/jsonapi/node/article/01000000-0000-4000-8000-000000000099/field_image",
        "writer:writer",
        Some(&named("pixel.png")),
        PIXEL,
    )
    .await;
    assert_eq!(r.status, 404, "{}", r.body);
    assert!(
        r.detail()
            .contains("jsonapi.node--article.file_upload.existing_resource")
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test(flavor = "multi_thread")]
async fn api_user_deletes() {
    let dir = install("userdel");
    let conn = connect(&dir).await;
    configure(&conn).await;
    let mut victims = Vec::new();
    for name in ["carol", "dave", "erin", "frank", "gina"] {
        victims.push(user_with_article(&conn, name, None).await);
    }
    let app = boot(&dir, &conn).await;
    let user_uuid = |uid: i64| {
        let conn = Arc::clone(&conn);
        async move { uuid_of(&conn, "users", "uid", uid).await }
    };
    let status_of = |uid: i64| format!("SELECT status FROM users_field_data WHERE uid = {uid}");
    let node_of = |nid: i64| format!("SELECT uid, status FROM node_field_data WHERE nid = {nid}");

    // Without `administer users` / `cancel account`: 403.
    let (carol, carol_nid) = victims[0];
    let r = send(
        &app,
        "DELETE",
        &format!("/jsonapi/user/user/{}", user_uuid(carol).await),
        "dave:dave",
        &[],
        b"",
    )
    .await;
    assert_eq!(
        (r.status, r.detail().as_str()),
        (403, "The 'cancel account' permission is required.")
    );
    let r = send(
        &app,
        "DELETE",
        &format!("/user/{carol}?_format=json"),
        "dave:dave",
        &[],
        b"",
    )
    .await;
    assert_eq!(r.status, 403, "{}", r.body);
    assert_eq!(
        r.body,
        "{\"message\":\"The \\u0027cancel account\\u0027 permission is required.\"}"
    );

    // user_cancel_block (the default): blocked, the content stays.
    let r = send(
        &app,
        "DELETE",
        &format!("/jsonapi/user/user/{}", user_uuid(carol).await),
        "admin:admin",
        &[],
        b"",
    )
    .await;
    assert_eq!(r.status, 204, "{}", r.body);
    assert_eq!(r.body, "");
    assert_eq!(rows(&conn, &status_of(carol)).await, vec!["0".to_owned()]);
    assert_eq!(
        rows(&conn, &node_of(carol_nid)).await,
        vec![format!("{carol}|1")]
    );
    assert_eq!(
        rows(
            &conn,
            "SELECT type, message, variables FROM watchdog WHERE type = 'user' ORDER BY wid DESC LIMIT 1"
        )
        .await,
        vec![
            "user|Blocked user: %name %email.|a:2:{s:5:\"%name\";s:5:\"carol\";s:6:\"%email\";s:19:\"<carol@example.com>\";}"
                .to_owned()
        ]
    );

    // user_cancel_block_unpublish: blocked, the article unpublished.
    let (dave, dave_nid) = victims[1];
    set_cancel_method(&conn, "user_cancel_block_unpublish").await;
    let r = send(
        &app,
        "DELETE",
        &format!("/jsonapi/user/user/{}", user_uuid(dave).await),
        "admin:admin",
        &[],
        b"",
    )
    .await;
    assert_eq!(r.status, 204, "{}", r.body);
    assert_eq!(rows(&conn, &status_of(dave)).await, vec!["0".to_owned()]);
    assert_eq!(
        rows(&conn, &node_of(dave_nid)).await,
        vec![format!("{dave}|0")]
    );

    // user_cancel_reassign: deleted, the article belongs to anonymous.
    let (erin, erin_nid) = victims[2];
    set_cancel_method(&conn, "user_cancel_reassign").await;
    let r = send(
        &app,
        "DELETE",
        &format!("/jsonapi/user/user/{}", user_uuid(erin).await),
        "admin:admin",
        &[],
        b"",
    )
    .await;
    assert_eq!(r.status, 204, "{}", r.body);
    assert!(rows(&conn, &status_of(erin)).await.is_empty());
    assert_eq!(
        rows(&conn, &node_of(erin_nid)).await,
        vec!["0|1".to_owned()]
    );

    // user_cancel_delete: the account and its content are deleted.
    let (frank, frank_nid) = victims[3];
    set_cancel_method(&conn, "user_cancel_delete").await;
    let r = send(
        &app,
        "DELETE",
        &format!("/jsonapi/user/user/{}", user_uuid(frank).await),
        "admin:admin",
        &[],
        b"",
    )
    .await;
    assert_eq!(r.status, 204, "{}", r.body);
    assert!(rows(&conn, &status_of(frank)).await.is_empty());
    assert!(rows(&conn, &node_of(frank_nid)).await.is_empty());

    // REST: `$entity->delete()` whatever the cancel method (block here):
    // the account and its nodes go, a `rest` notice.
    set_cancel_method(&conn, "user_cancel_block").await;
    let (gina, gina_nid) = victims[4];
    let r = send(
        &app,
        "DELETE",
        &format!("/user/{gina}?_format=json"),
        "admin:admin",
        &[],
        b"",
    )
    .await;
    assert_eq!(r.status, 204, "{}", r.body);
    assert!(rows(&conn, &status_of(gina)).await.is_empty());
    assert!(rows(&conn, &node_of(gina_nid)).await.is_empty());
    assert_eq!(
        rows(
            &conn,
            "SELECT type, message, variables FROM watchdog WHERE type = 'rest' ORDER BY wid DESC LIMIT 1"
        )
        .await,
        vec![format!(
            "rest|Deleted entity %type with ID %id.|a:2:{{s:5:\"%type\";s:4:\"user\";s:3:\"%id\";s:1:\"{gina}\";}}"
        )]
    );
    let r = send(
        &app,
        "DELETE",
        "/user/99?_format=json",
        "admin:admin",
        &[],
        b"",
    )
    .await;
    assert_eq!(r.status, 404, "{}", r.body);
    let _ = std::fs::remove_dir_all(&dir);
}
