//! JSON:API and REST writes of a moderated bundle on a Rupal site (`standard` on SQLite, then `rupal pm:install
//! workflows content_moderation jsonapi rest basic_auth serialization`; the
//! `editorial` workflow over `page`, JSON:API writes on,
//! `rest.resource.entity.node` in `json`), served in process with HTTP
//! Basic credentials:
//!
//! - JSON:API: `POST` as Draft (unpublished, a `draft` state row), the
//!   default state of a `POST` without one, `PATCH` to Published, `PATCH`
//!   to Draft (a pending revision: the response is the pending revision with
//!   its `latest-version` link, the default revision stays published), the
//!   next `PATCH` (400: a working copy), an invalid transition and a
//!   transition without permission (422 with PHP's messages), `status` in
//!   a `POST` (403: "Cannot edit the published field of moderated
//!   entities."), `DELETE` (the `content_moderation_state` rows go too);
//! - REST (`json`): the same steps with `[{"value": ...}]` items and REST's
//!   messages;
//! - `moderation_state` in the responses of an unmoderated bundle of the
//!   same entity type (`null` in JSON:API, `[]` in REST).
//!
//! No Drupal file is read. The PHP parity of the same requests is
//! `parity/jsonapi/moderation.jsonl` (scratch site, docs/guides/modules/jsonapi.md).

// Integration test helpers may unwrap and panic.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use axum::body::Body;
use axum::http::{Request, header};
use rupal_database::{Connection, ConnectionOptions};
use rupal_entity::save::SaveContext;
use rupal_entity::sql::SqlContentEntityStorage;
use rupal_php_compat::{PhpArray, Value};
use serde_json::{Value as Json, json};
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

const API: &str = "application/vnd.api+json";
const JSON: &str = "application/json";
const C: &str = "/jsonapi/node/page";
const D1: &str = "03000000-0000-4000-8000-000000000001";
const D2: &str = "03000000-0000-4000-8000-000000000002";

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
    let dir = std::env::temp_dir().join(format!("rupal-cm-api-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for d in ["files", "private", "tmp"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    std::fs::write(
        dir.join("settings.toml"),
        format!(
            "hash_salt = \"rupal-cm-api-salt-0123456789abcdef\"\n\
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
        &[
            "pm:install",
            "workflows",
            "content_moderation",
            "jsonapi",
            "rest",
            "basic_auth",
            "serialization",
            "-y",
        ],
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
    body: String,
}

impl Response {
    fn json(&self) -> Json {
        serde_json::from_str(&self.body).unwrap_or_else(|e| panic!("{e}: {}", self.body))
    }
}

/// A request as `user` (`name:password`) with a JSON body (`Null`: none).
async fn send(
    app: &axum::Router,
    method: &str,
    uri: &str,
    user: &str,
    content_type: &str,
    body: &Json,
) -> Response {
    let mut req = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::HOST, "127.0.0.1")
        .header(
            header::AUTHORIZATION,
            format!("Basic {}", base64(user.as_bytes())),
        );
    let body = if body.is_null() {
        String::new()
    } else {
        req = req.header(header::CONTENT_TYPE, content_type);
        body.to_string()
    };
    let r = app
        .clone()
        .oneshot(req.body(Body::from(body)).unwrap())
        .await
        .unwrap();
    let status = r.status().as_u16();
    let body = axum::body::to_bytes(r.into_body(), usize::MAX)
        .await
        .unwrap();
    Response {
        status,
        body: String::from_utf8_lossy(&body).into_owned(),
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

/// The `editorial` workflow over `page`, JSON:API writes, the REST node
/// resource, the `moderator` role (create/edit/delete pages, the
/// transitions create_new_draft and publish, not archive) and its user.
async fn configure(conn: &Connection) {
    let mut workflow = read_config(conn, "workflows.workflow.editorial").await;
    let Some(Value::Array(settings)) = workflow.get_mut("type_settings") else {
        panic!("editorial type_settings");
    };
    let mut types = PhpArray::new();
    types.insert("node", list(&["page"]));
    settings.insert("entity_types", Value::Array(types));
    write_config(conn, "workflows.workflow.editorial", workflow).await;

    let mut jsonapi = read_config(conn, "jsonapi.settings").await;
    jsonapi.insert("read_only", Value::Bool(false));
    write_config(conn, "jsonapi.settings", jsonapi).await;

    let mut role = read_config(conn, "user.role.authenticated").await;
    role.insert("id", Value::str("moderator"));
    role.insert("label", Value::str("Moderator"));
    role.insert("uuid", Value::str("0c000000-0000-4000-8000-000000000003"));
    role.insert("weight", Value::Int(5));
    role.insert(
        "permissions",
        list(&[
            "access content",
            "create page content",
            "delete any page content",
            "edit any page content",
            "use editorial transition create_new_draft",
            "use editorial transition publish",
            "view any unpublished content",
        ]),
    );
    write_config(conn, "user.role.moderator", role).await;

    let mut configuration = PhpArray::new();
    configuration.insert("methods", list(&["GET", "POST", "PATCH", "DELETE"]));
    configuration.insert("formats", list(&["json"]));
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
    write_config(conn, "rest.resource.entity.node", rest).await;

    let t = rupal_entity::entity_type::entity_type("user").unwrap();
    let storage = SqlContentEntityStorage::new(conn, t).await.unwrap();
    let time = rupal_kernel::ManualTime::new(1_767_225_600);
    let ctx = SaveContext {
        time: &time,
        current_user: 1,
        default_langcode: "en",
    };
    // A hash (the storage keeps `pass` as given).
    let pass = rupal_password::password_hash(
        b"moderator",
        rupal_password::Algorithm::Bcrypt,
        &rupal_password::PasswordOptions {
            cost: Some(4),
            ..Default::default()
        },
    )
    .unwrap();
    let values = vec![
        ("name".to_owned(), Value::str("moderator")),
        ("mail".to_owned(), Value::str("moderator@example.com")),
        ("pass".to_owned(), Value::str(&pass)),
        ("status".to_owned(), Value::Int(1)),
    ];
    let mut user = storage.create(&values, &ctx).await.unwrap();
    let uid = storage.save(&mut user, &ctx).await.unwrap();
    conn.query(
        "INSERT INTO {user__roles} ([bundle], [deleted], [entity_id], [revision_id], [langcode], [delta], [roles_target_id]) VALUES ('user', 0, :uid, :uid, 'en', 0, 'moderator')",
        &rupal_database::args![":uid" => uid],
    )
    .await
    .unwrap();
}

/// `nid`: the `vid`, `status` and title of the default revision, and every
/// revision as `vid|status|title|revision_default`.
async fn node_rows(conn: &Connection, nid: i64) -> (String, Vec<String>) {
    let default = rows(
        conn,
        &format!("SELECT vid, status, title FROM node_field_data WHERE nid = {nid}"),
    )
    .await
    .join(";");
    let revisions = rows(
        conn,
        &format!(
            "SELECT r.vid, f.status, f.title, r.revision_default FROM node_revision r \
             JOIN node_field_revision f ON f.vid = r.vid WHERE r.nid = {nid} ORDER BY r.vid"
        ),
    )
    .await;
    (default, revisions)
}

/// The `content_moderation_state_field_revision` rows of a node as
/// `content_entity_revision_id|moderation_state`, and the state of the
/// `content_moderation_state_field_data` row.
async fn state_rows(conn: &Connection, nid: i64) -> (Vec<String>, Vec<String>) {
    let revisions = rows(
        conn,
        &format!(
            "SELECT content_entity_revision_id, moderation_state \
             FROM content_moderation_state_field_revision \
             WHERE content_entity_type_id = 'node' AND content_entity_id = {nid} ORDER BY revision_id"
        ),
    )
    .await;
    let data = rows(
        conn,
        &format!(
            "SELECT content_entity_revision_id, moderation_state \
             FROM content_moderation_state_field_data \
             WHERE content_entity_type_id = 'node' AND content_entity_id = {nid}"
        ),
    )
    .await;
    (revisions, data)
}

async fn nid_of(conn: &Connection, uuid: &str) -> i64 {
    rows(conn, &format!("SELECT nid FROM node WHERE uuid = '{uuid}'"))
        .await
        .first()
        .unwrap_or_else(|| panic!("no node {uuid}"))
        .parse()
        .unwrap()
}

fn doc(uuid: Option<&str>, attributes: Json) -> Json {
    let mut data = json!({"type": "node--page", "attributes": attributes});
    if let Some(u) = uuid {
        data["id"] = json!(u);
    }
    json!({ "data": data })
}

fn error_detail(r: &Response) -> String {
    r.json()["errors"][0]["detail"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

/// The server's workers have 16 MiB stacks (`WORKER_STACK_SIZE` in
/// `src/main.rs`); a request test on the default 2 MiB test thread can
/// overflow in the `drupal-themes` build.
#[test]
fn jsonapi_and_rest_writes_of_a_moderated_bundle() {
    std::thread::Builder::new()
        .stack_size(16 * 1024 * 1024)
        .spawn(|| {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(moderated_writes());
        })
        .unwrap()
        .join()
        .unwrap();
}

async fn moderated_writes() {
    let dir = install();
    let conn = connect(&dir).await;
    configure(&conn).await;
    let app = boot(&dir, &conn).await;
    let m = "moderator:moderator";
    let admin = "admin:admin";

    // JSON:API POST as Draft: unpublished, a `draft` state row.
    let r = send(
        &app,
        "POST",
        C,
        m,
        API,
        &doc(
            Some(D1),
            json!({"title": "Draft page", "moderation_state": "draft"}),
        ),
    )
    .await;
    assert_eq!(r.status, 201, "{}", r.body);
    let a = &r.json()["data"]["attributes"];
    assert_eq!(a["moderation_state"], json!("draft"));
    assert_eq!(a["status"], json!(false));
    let names: Vec<&String> = a.as_object().unwrap().keys().collect();
    let at = |n: &str| names.iter().position(|k| *k == n).unwrap();
    assert_eq!(at("moderation_state") + 1, at("path"), "{names:?}");
    let d1 = nid_of(&conn, D1).await;
    let (default, revisions) = node_rows(&conn, d1).await;
    assert_eq!(revisions.len(), 1);
    assert!(default.ends_with("|0|Draft page"), "{default}");
    let (states, data) = state_rows(&conn, d1).await;
    assert_eq!(states.len(), 1);
    assert!(states[0].ends_with("|draft"), "{states:?}");
    assert_eq!(data.len(), 1);

    // Without a state: the workflow's default state (draft).
    let r = send(
        &app,
        "POST",
        C,
        m,
        API,
        &doc(Some(D2), json!({"title": "Default state"})),
    )
    .await;
    assert_eq!(r.status, 201, "{}", r.body);
    assert_eq!(r.json()["data"]["attributes"]["moderation_state"], "draft");

    // `status` is not editable on a moderated bundle.
    let r = send(
        &app,
        "POST",
        C,
        m,
        API,
        &doc(None, json!({"title": "With status", "status": true})),
    )
    .await;
    assert_eq!(r.status, 403, "{}", r.body);
    assert_eq!(
        error_detail(&r),
        "The current user is not allowed to POST the selected field (status). Cannot edit the published field of moderated entities."
    );
    // An unknown state and an invalid transition: 422.
    let r = send(
        &app,
        "POST",
        C,
        m,
        API,
        &doc(None, json!({"title": "Bogus", "moderation_state": "bogus"})),
    )
    .await;
    assert_eq!(r.status, 422, "{}", r.body);
    assert_eq!(
        error_detail(&r),
        "moderation_state: State bogus does not exist on Editorial workflow"
    );
    assert_eq!(
        r.json()["errors"][0]["source"]["pointer"],
        "/data/attributes/moderation_state"
    );
    let r = send(
        &app,
        "POST",
        C,
        m,
        API,
        &doc(
            None,
            json!({"title": "Archived", "moderation_state": "archived"}),
        ),
    )
    .await;
    assert_eq!(r.status, 422, "{}", r.body);
    assert_eq!(
        error_detail(&r),
        "moderation_state: Invalid state transition from Draft to Archived"
    );

    // PATCH Draft to Published: a new default revision, published.
    let r = send(
        &app,
        "PATCH",
        &format!("{C}/{D1}"),
        m,
        API,
        &doc(Some(D1), json!({"moderation_state": "published"})),
    )
    .await;
    assert_eq!(r.status, 200, "{}", r.body);
    assert_eq!(r.json()["data"]["attributes"]["status"], json!(true));
    let (default, revisions) = node_rows(&conn, d1).await;
    assert_eq!(revisions.len(), 2, "{revisions:?}");
    assert!(default.ends_with("|1|Draft page"), "{default}");

    // PATCH Published to Draft: a pending revision; the response is the
    // pending revision, the default revision stays published.
    let r = send(
        &app,
        "PATCH",
        &format!("{C}/{D1}"),
        m,
        API,
        &doc(
            Some(D1),
            json!({"title": "Pending draft", "moderation_state": "draft"}),
        ),
    )
    .await;
    assert_eq!(r.status, 200, "{}", r.body);
    let j = r.json();
    assert_eq!(j["data"]["attributes"]["title"], "Pending draft");
    assert_eq!(j["data"]["attributes"]["moderation_state"], "draft");
    assert_eq!(j["data"]["attributes"]["status"], json!(false));
    assert!(
        j["data"]["links"]["latest-version"]["href"]
            .as_str()
            .unwrap()
            .ends_with("?resourceVersion=rel%3Alatest-version"),
        "{}",
        r.body
    );
    let (default, revisions) = node_rows(&conn, d1).await;
    assert_eq!(revisions.len(), 3, "{revisions:?}");
    assert!(default.ends_with("|1|Draft page"), "{default}");
    assert!(
        revisions[2].ends_with("|0|Pending draft|0"),
        "{revisions:?}"
    );
    let (states, data) = state_rows(&conn, d1).await;
    assert_eq!(states.len(), 3, "{states:?}");
    assert!(states[2].ends_with("|draft"), "{states:?}");
    assert!(data[0].ends_with("|published"), "{data:?}");
    // GET: the default revision.
    let r = send(&app, "GET", &format!("{C}/{D1}"), m, API, &Json::Null).await;
    assert_eq!(r.status, 200, "{}", r.body);
    assert_eq!(
        r.json()["data"]["attributes"]["moderation_state"],
        "published"
    );

    // The next PATCH: the working copy is not supported (400).
    let r = send(
        &app,
        "PATCH",
        &format!("{C}/{D1}"),
        m,
        API,
        &doc(Some(D1), json!({"title": "Again"})),
    )
    .await;
    assert_eq!(r.status, 400, "{}", r.body);
    assert_eq!(
        error_detail(&r),
        "Updating a resource object that has a working copy is not yet supported. See https://www.drupal.org/project/drupal/issues/2795279."
    );
    // An invalid transition (draft to archived), then a transition without
    // permission: 422.
    let r = send(
        &app,
        "PATCH",
        &format!("{C}/{D2}"),
        m,
        API,
        &doc(Some(D2), json!({"moderation_state": "archived"})),
    )
    .await;
    assert_eq!(r.status, 422, "{}", r.body);
    assert_eq!(
        error_detail(&r),
        "moderation_state: Invalid state transition from Draft to Archived"
    );
    let r = send(
        &app,
        "PATCH",
        &format!("{C}/{D2}"),
        m,
        API,
        &doc(Some(D2), json!({"moderation_state": "published"})),
    )
    .await;
    assert_eq!(r.status, 200, "{}", r.body);
    let r = send(
        &app,
        "PATCH",
        &format!("{C}/{D2}"),
        m,
        API,
        &doc(Some(D2), json!({"moderation_state": "archived"})),
    )
    .await;
    assert_eq!(r.status, 422, "{}", r.body);
    assert_eq!(
        error_detail(&r),
        "moderation_state: You do not have access to transition from Published to Archived"
    );
    let r = send(
        &app,
        "PATCH",
        &format!("{C}/{D2}"),
        admin,
        API,
        &doc(Some(D2), json!({"moderation_state": "archived"})),
    )
    .await;
    assert_eq!(r.status, 200, "{}", r.body);
    assert_eq!(r.json()["data"]["attributes"]["status"], json!(false));

    // DELETE: the node and its moderation state rows.
    let r = send(&app, "DELETE", &format!("{C}/{D1}"), m, API, &Json::Null).await;
    assert_eq!(r.status, 204, "{}", r.body);
    assert_eq!(node_rows(&conn, d1).await.1.len(), 0);
    assert_eq!(state_rows(&conn, d1).await, (Vec::new(), Vec::new()));

    // REST: POST as Draft.
    let r = send(
        &app,
        "POST",
        "/node?_format=json",
        m,
        JSON,
        &json!({"type": [{"target_id": "page"}], "title": [{"value": "REST draft"}],
                "moderation_state": [{"value": "draft"}]}),
    )
    .await;
    assert_eq!(r.status, 201, "{}", r.body);
    let j = r.json();
    assert_eq!(j["moderation_state"], json!([{"value": "draft"}]));
    assert_eq!(j["status"], json!([{"value": false}]));
    let rest = j["nid"][0]["value"].as_i64().unwrap();
    let r = send(
        &app,
        "POST",
        "/node?_format=json",
        m,
        JSON,
        &json!({"type": [{"target_id": "page"}], "title": [{"value": "REST status"}],
                "status": [{"value": true}]}),
    )
    .await;
    assert_eq!(r.status, 403, "{}", r.body);
    assert_eq!(
        r.body,
        "{\"message\":\"Access denied on creating field \\u0027status\\u0027.\"}"
    );
    // PATCH to Published, then to Draft (pending), then over the default
    // revision again (REST has no working copy check).
    let node = format!("/node/{rest}?_format=json");
    let r = send(
        &app,
        "PATCH",
        &node,
        m,
        JSON,
        &json!({"type": [{"target_id": "page"}], "moderation_state": [{"value": "published"}]}),
    )
    .await;
    assert_eq!(r.status, 200, "{}", r.body);
    assert_eq!(r.json()["status"], json!([{"value": true}]));
    let r = send(
        &app,
        "PATCH",
        &node,
        m,
        JSON,
        &json!({"type": [{"target_id": "page"}], "title": [{"value": "REST pending"}],
                "moderation_state": [{"value": "draft"}]}),
    )
    .await;
    assert_eq!(r.status, 200, "{}", r.body);
    let j = r.json();
    assert_eq!(j["title"], json!([{"value": "REST pending"}]));
    assert_eq!(j["moderation_state"], json!([{"value": "draft"}]));
    let (default, revisions) = node_rows(&conn, rest).await;
    assert!(default.ends_with("|1|REST draft"), "{default}");
    assert_eq!(revisions.len(), 3, "{revisions:?}");
    let r = send(
        &app,
        "PATCH",
        &node,
        m,
        JSON,
        &json!({"type": [{"target_id": "page"}], "title": [{"value": "REST over"}]}),
    )
    .await;
    assert_eq!(r.status, 200, "{}", r.body);
    assert_eq!(
        r.json()["moderation_state"],
        json!([{"value": "published"}])
    );
    let (default, revisions) = node_rows(&conn, rest).await;
    assert!(default.ends_with("|1|REST over"), "{default}");
    assert_eq!(revisions.len(), 4, "{revisions:?}");
    // Invalid: no archive permission; `status` denied with the reason.
    let r = send(
        &app,
        "PATCH",
        &node,
        m,
        JSON,
        &json!({"type": [{"target_id": "page"}], "moderation_state": [{"value": "archived"}]}),
    )
    .await;
    assert_eq!(r.status, 422, "{}", r.body);
    assert_eq!(
        r.body,
        "{\"message\":\"Unprocessable Entity: validation failed.\\nmoderation_state: You do not have access to transition from Published to Archived\\n\"}"
    );
    let r = send(
        &app,
        "PATCH",
        &node,
        m,
        JSON,
        &json!({"type": [{"target_id": "page"}], "status": [{"value": false}]}),
    )
    .await;
    assert_eq!(r.status, 403, "{}", r.body);
    assert_eq!(
        r.body,
        "{\"message\":\"Access denied on updating field \\u0027status\\u0027. Cannot edit the published field of moderated entities.\"}"
    );
    let (states, _) = state_rows(&conn, rest).await;
    assert_eq!(
        states
            .iter()
            .map(|s| s.split('|').nth(1).unwrap())
            .collect::<Vec<_>>(),
        ["draft", "published", "draft", "published"]
    );
    let r = send(&app, "DELETE", &node, m, JSON, &Json::Null).await;
    assert_eq!(r.status, 204, "{}", r.body);
    assert_eq!(state_rows(&conn, rest).await, (Vec::new(), Vec::new()));

    // An unmoderated bundle of the same entity type: an empty field.
    let r = send(
        &app,
        "POST",
        "/node?_format=json",
        admin,
        JSON,
        &json!({"type": [{"target_id": "page"}], "title": [{"value": "x"}]}),
    )
    .await;
    assert_eq!(r.status, 201, "{}", r.body);
    let mut workflow = read_config(&conn, "workflows.workflow.editorial").await;
    if let Some(Value::Array(settings)) = workflow.get_mut("type_settings") {
        settings.insert("entity_types", Value::Array(PhpArray::new()));
    }
    // Another bundle keeps the entity type moderated (the field stays).
    let Some(Value::Array(settings)) = workflow.get_mut("type_settings") else {
        panic!("type_settings");
    };
    let mut types = PhpArray::new();
    types.insert("node", list(&["article"]));
    settings.insert("entity_types", Value::Array(types));
    write_config(&conn, "workflows.workflow.editorial", workflow).await;
    let id = r.json()["nid"][0]["value"].as_i64().unwrap();
    let r = send(
        &app,
        "GET",
        &format!("/node/{id}?_format=json"),
        admin,
        JSON,
        &Json::Null,
    )
    .await;
    assert_eq!(r.status, 200, "{}", r.body);
    assert_eq!(r.json()["moderation_state"], json!([]));
    let uuid = r.json()["uuid"][0]["value"].as_str().unwrap().to_owned();
    let r = send(&app, "GET", &format!("{C}/{uuid}"), admin, API, &Json::Null).await;
    assert_eq!(r.status, 200, "{}", r.body);
    assert_eq!(
        r.json()["data"]["attributes"]["moderation_state"],
        Json::Null
    );
    let _ = std::fs::remove_dir_all(&dir);
}
