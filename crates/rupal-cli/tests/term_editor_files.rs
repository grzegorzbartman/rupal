//! `editor_file_reference` in a term description: the term page (the `taxonomy_term` view's `entity` area,
//! `TermViewBuilder` in `modules/views/src/style.rs`) renders a
//! description with a `data-entity-uuid` image through the processed text
//! path like a node body, instead of answering 501. `standard` on SQLite
//! with Rupal's themes, served in process. PHP parity of the same pages:
//! `parity/journeys/block-content-filters/journey.py` (`term-image`,
//! `term-missing-file`).
//!
//! No Drupal file is read.

// Integration test helpers may unwrap and panic.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use axum::body::Body;
use axum::http::{Request, header};
use rupal_database::{Connection, ConnectionOptions, Value as DbValue};
use rupal_entity::save::SaveContext;
use rupal_entity::sql::{Item, SqlContentEntityStorage};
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

/// Installs `standard` (Rupal's defaults).
fn install(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rupal-term-files-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for d in ["files", "private", "tmp"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    std::fs::write(
        dir.join("settings.toml"),
        format!(
            "hash_salt = \"rupal-term-files-salt-0123456789abcdef\"\n\
             file_public_path = \"{d}/files\"\n\
             file_public_base_url = \"/files\"\n\
             file_private_path = \"{d}/private\"\n\
             file_temp_path = \"{d}/tmp\"\n\n\
             [databases.default.default]\n\
             driver = \"sqlite\"\n\
             database = \"{d}/db.sqlite\"\n",
            d = dir.display()
        ),
    )
    .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_rupal"))
        .args(["--settings", "settings.toml", "site:install", "standard"])
        .args(["--account-pass", "admin", "--site-name", "Rupal"])
        .current_dir(&dir)
        .env_remove("RUPAL_DATABASE_URL")
        .env_remove("RUPAL_HASH_SALT")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "site:install standard: {}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    dir
}

async fn boot(dir: &Path) -> (axum::Router, Arc<Connection>) {
    let settings = rupal_cli::load_settings(Some(&dir.join("settings.toml"))).unwrap();
    let conn = Arc::new(
        Connection::connect(
            &format!("sqlite://{}", dir.join("db.sqlite").display()),
            ConnectionOptions::default(),
        )
        .await
        .unwrap(),
    );
    let site = rupal_http::HttpSite::boot(
        settings,
        Arc::clone(&conn),
        rupal_http::SiteOptions {
            site_root: Some(dir.to_path_buf()),
            debug_login: true,
            ..Default::default()
        },
    )
    .await
    .unwrap();
    (Arc::new(site).router(), conn)
}

/// GET `uri` anonymously: status and body.
async fn get(app: &axum::Router, uri: &str) -> (u16, String) {
    let req = Request::builder()
        .method("GET")
        .uri(uri)
        .header(header::HOST, "127.0.0.1")
        .body(Body::empty())
        .unwrap();
    let r = app.clone().oneshot(req).await.unwrap();
    let status = r.status().as_u16();
    let body = axum::body::to_bytes(r.into_body(), usize::MAX)
        .await
        .unwrap();
    (status, String::from_utf8_lossy(&body).into_owned())
}

async fn save(
    conn: &Connection,
    entity_type: &str,
    values: &[(&str, Value)],
    items: &[(&str, Vec<Item>)],
) -> i64 {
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
    for (field, list) in items {
        entity.set(field, list.clone());
    }
    storage.save(&mut entity, &ctx).await.unwrap()
}

fn item(pairs: &[(&str, DbValue)]) -> Item {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), v.clone()))
        .collect()
}

/// The `<img>` tags of a page that reference a file by UUID.
fn file_images(page: &str) -> Vec<String> {
    regex::Regex::new(r"<img\b[^>]*data-entity-uuid[^>]*>")
        .unwrap()
        .find_iter(page)
        .map(|m| m.as_str().to_owned())
        .collect()
}

/// A 3x2 PNG.
const PNG_HEX: &str = "89504e470d0a1a0a0000000d49484452000000030000000208020000001216f14d0000001049444154789c63f8cfc000410c70160041d205fb87f0b9480000000049454e44ae426082";

#[tokio::test]
async fn term_description_file_references() {
    let dir = install("term");
    let (app, conn) = boot(&dir).await;
    // The image in the public files and its `file_managed` row.
    let png: Vec<u8> = (0..PNG_HEX.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&PNG_HEX[i..i + 2], 16).unwrap())
        .collect();
    std::fs::write(dir.join("files/term-image.png"), &png).unwrap();
    let uuid = "6f1a5c1e-0d6b-4c55-9d0e-2b7c1f4a9e01";
    conn.query(
        &format!(
            "INSERT INTO {{file_managed}} (fid, uuid, langcode, uid, filename, uri, filemime, \
             filesize, status, created, changed) VALUES (1, '{uuid}', 'en', 1, \
             'term-image.png', 'public://term-image.png', 'image/png', {}, 1, 1767225600, \
             1767225600)",
            png.len()
        ),
        &rupal_database::Args::new(),
    )
    .await
    .unwrap();
    let description = |img: &str| {
        vec![item(&[
            ("value", DbValue::Str(format!("<p>Pictured</p>{img}"))),
            ("format", DbValue::Str("basic_html".into())),
        ])]
    };
    let pictured = save(
        &conn,
        "taxonomy_term",
        &[("vid", Value::str("tags")), ("name", Value::str("Pictured"))],
        &[(
            "description",
            description(&format!(
                "<img data-entity-type=\"file\" data-entity-uuid=\"{uuid}\" src=\"/old.png\" alt=\"Term image\">"
            )),
        )],
    )
    .await;
    let missing = save(
        &conn,
        "taxonomy_term",
        &[("vid", Value::str("tags")), ("name", Value::str("Missing"))],
        &[(
            "description",
            description(
                "<img data-entity-type=\"file\" data-entity-uuid=\"00000000-0000-0000-0000-000000000000\" src=\"/gone.png\" alt=\"Gone\">",
            ),
        )],
    )
    .await;

    // The file's URL replaces the stored `src` (EditorFileReference::process()).
    let (status, page) = get(&app, &format!("/taxonomy/term/{pictured}")).await;
    assert_eq!(status, 200, "{page}");
    let images = file_images(&page);
    assert_eq!(images.len(), 1, "{page}");
    assert!(
        images[0].contains("src=\"/files/term-image.png\""),
        "{}",
        images[0]
    );
    assert!(images[0].contains(&format!("data-entity-uuid=\"{uuid}\"")));

    // An unknown UUID keeps the image tag and the page renders (no 501).
    let (status, page) = get(&app, &format!("/taxonomy/term/{missing}")).await;
    assert_eq!(status, 200, "{page}");
    assert_eq!(file_images(&page).len(), 1, "{page}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// GET `uri`: the first `Set-Cookie` (`name=value`).
async fn login_cookie(app: &axum::Router, name: &str) -> String {
    let req = Request::builder()
        .method("GET")
        .uri(format!("/_rupal/debug/login?name={name}"))
        .header(header::HOST, "127.0.0.1")
        .body(Body::empty())
        .unwrap();
    let r = app.clone().oneshot(req).await.unwrap();
    assert_eq!(r.status().as_u16(), 200);
    r.headers()
        .get(header::SET_COOKIE)
        .unwrap()
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned()
}

/// POST an urlencoded `body` with the session of `cookie`.
async fn post(app: &axum::Router, uri: &str, cookie: &str, body: String) -> (u16, String) {
    let req = Request::builder()
        .method("POST")
        .uri(uri)
        .header(header::HOST, "127.0.0.1")
        .header(header::COOKIE, cookie)
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(Body::from(body))
        .unwrap();
    let r = app.clone().oneshot(req).await.unwrap();
    let status = r.status().as_u16();
    let body = axum::body::to_bytes(r.into_body(), usize::MAX)
        .await
        .unwrap();
    (status, String::from_utf8_lossy(&body).into_owned())
}

fn urlencode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// `ContextualController::render()` of a content block's group: the "Edit" link of `block_content.block_edit`
/// needs `_entity_access: block_content.update`, which rupal-http computes
/// for the posted IDs (before, the group rendered as `""`).
#[tokio::test]
async fn contextual_links_of_content_blocks() {
    let dir = install("contextual");
    let (app, conn) = boot(&dir).await;
    let id = save(
        &conn,
        "block_content",
        &[
            ("type", Value::str("basic")),
            ("info", Value::str("Contextual block")),
            ("reusable", Value::Bool(true)),
        ],
        &[],
    )
    .await;
    // The first token check makes `system.private_key` (`PrivateKey::get()`).
    let cookie = login_cookie(&app, "admin").await;
    let (status, _) = post(
        &app,
        "/contextual/render?_wrapper_format=json",
        &cookie,
        "ids%5B%5D=x&tokens%5B%5D=y".to_owned(),
    )
    .await;
    assert_eq!(status, 400);
    let stored = conn
        .fetch_field(
            "SELECT value FROM {key_value} WHERE collection = 'state' AND name = 'system.private_key'",
            &rupal_database::Args::new(),
        )
        .await
        .unwrap()
        .and_then(|v| v.to_php_string())
        .unwrap();
    let private_key = rupal_keyvalue::decode_stored_php(stored.as_bytes())
        .unwrap()
        .as_str()
        .unwrap()
        .to_owned();
    let key = format!("rupal-term-files-salt-0123456789abcdef{private_key}");
    let contextual_id = format!("block_content:block_content={id}:changed=1767225600&langcode=en");
    let token = rupal_component::crypt::hmac_base64(contextual_id.as_bytes(), key.as_bytes());
    let (status, body) = post(
        &app,
        "/contextual/render?_wrapper_format=json&destination=/",
        &cookie,
        format!(
            "ids%5B%5D={}&tokens%5B%5D={}",
            urlencode(&contextual_id),
            urlencode(&token)
        ),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    let json: serde_json::Value = serde_json::from_str(&body).unwrap();
    let expected = format!(
        "<ul class=\"contextual-links\"><li class=\"block-contentblock-edit\"><a href=\"/admin/content/block/{id}\">Edit</a></li></ul>"
    );
    assert_eq!(
        json[&contextual_id].as_str(),
        Some(expected.as_str()),
        "{body}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
