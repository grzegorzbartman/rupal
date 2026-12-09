//! The database statements of uncached pages (the benchmark of 2026-12-04,
//! "Main causes" item 1): a views page of node
//! teasers loads its nodes with one statement per table
//! (`loadMultiple()`), and the teasers' authors and tags with one
//! statement per entity type (`EntityReferenceFormatterBase::prepareView()`),
//! not one entity at a time. `standard` on SQLite with Rupal's themes,
//! served in process; the count is `rupal_http::QueryCount` of each
//! response. The same pages on MySQL with the legacy themes:
//! the benchmark of 2026-12-04, "Statements after the
//! multiple loads".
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

/// Installs `standard` (Rupal's defaults: the promoted content front page).
fn install(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rupal-page-queries-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for d in ["files", "private", "tmp"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    std::fs::write(
        dir.join("settings.toml"),
        format!(
            "hash_salt = \"rupal-page-queries-salt-0123456789abcdef\"\n\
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
            ..Default::default()
        },
    )
    .await
    .unwrap();
    (Arc::new(site).router(), conn)
}

/// GET `uri` anonymously: status, body and the statement count.
async fn get(app: &axum::Router, uri: &str) -> (u16, String, u64) {
    let req = Request::builder()
        .method("GET")
        .uri(uri)
        .header(header::HOST, "127.0.0.1")
        .body(Body::empty())
        .unwrap();
    let r = app.clone().oneshot(req).await.unwrap();
    let status = r.status().as_u16();
    let count = r
        .extensions()
        .get::<rupal_http::QueryCount>()
        .map(|c| c.0)
        .expect("QueryCount extension");
    let body = axum::body::to_bytes(r.into_body(), usize::MAX)
        .await
        .unwrap();
    (status, String::from_utf8_lossy(&body).into_owned(), count)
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

#[tokio::test]
async fn views_pages_load_entities_together() {
    let dir = install("views");
    let (app, conn) = boot(&dir).await;
    let mut tids = Vec::new();
    for i in 1..=7 {
        tids.push(
            save(
                &conn,
                "taxonomy_term",
                &[
                    ("vid", Value::str("tags")),
                    ("name", Value::str(&format!("Tag {i}"))),
                ],
                &[],
            )
            .await,
        );
    }
    // 11 promoted articles: the front page shows 10 teasers on its first
    // page and 1 on its second.
    let mut nids = Vec::new();
    for i in 1..=11_usize {
        let tags = vec![
            item(&[("target_id", DbValue::Int(tids[i % 7]))]),
            item(&[("target_id", DbValue::Int(tids[(i + 3) % 7]))]),
        ];
        let body = vec![item(&[
            (
                "value",
                DbValue::Str(format!("<p>Body of article {i}.</p>")),
            ),
            ("summary", DbValue::Str(String::new())),
            ("format", DbValue::Str("basic_html".into())),
        ])];
        nids.push(
            save(
                &conn,
                "node",
                &[
                    ("type", Value::str("article")),
                    ("title", Value::str(&format!("Article {i}"))),
                    ("uid", Value::Int(1)),
                    ("status", Value::Int(1)),
                    ("promote", Value::Int(1)),
                ],
                &[("field_tags", tags), ("body", body)],
            )
            .await,
        );
    }

    // Warm the caches that every page shares (config, routes) and the
    // teasers' render cache; each request below has a new query string,
    // so the page cache misses.
    let term_path = format!("/taxonomy/term/{}", tids[1]);
    let node_path = format!("/node/{}", nids[0]);
    for _ in 0..2 {
        for path in [
            "/node?page=0",
            "/node?page=1",
            term_path.as_str(),
            node_path.as_str(),
        ] {
            let sep = if path.contains('?') { '&' } else { '?' };
            let (status, _, _) = get(&app, &format!("{path}{sep}warm=1")).await;
            assert_eq!(status, 200, "{path}");
        }
    }

    let (status, first, count) = get(&app, "/node?page=0&nocache=1").await;
    assert_eq!(status, 200, "{first}");
    let (status, second, second_count) = get(&app, "/node?page=1&nocache=1").await;
    assert_eq!(status, 200, "{second}");
    let titles = |html: &str| {
        (1..=11)
            .filter(|i| html.contains(&format!("Article {i}<")))
            .count()
    };
    assert_eq!(titles(&first), 10, "{first}");
    assert_eq!(titles(&second), 1, "{second}");
    for i in 1..=7 {
        assert!(first.contains(&format!("Tag {i}<")), "Tag {i}: {first}");
    }
    let (status, term, term_count) = get(&app, &format!("{term_path}?nocache=1")).await;
    assert_eq!(status, 200, "{term}");
    for i in [1, 5, 8] {
        assert!(
            term.contains(&format!("Article {i}<")),
            "Article {i}: {term}"
        );
    }
    let (status, node, node_count) = get(&app, &format!("{node_path}?nocache=1")).await;
    assert_eq!(status, 200, "{node}");
    assert!(node.contains("Tag 2<") && node.contains("Tag 5<"), "{node}");
    eprintln!(
        "statements: /node page 0 (10 teasers) {count}, page 1 (1 teaser) {second_count}, \
         term (3 teasers) {term_count}, node {node_count}"
    );
    // Ten teasers cost (about) what one costs: the nodes, their authors,
    // tags and paths and the teasers' render cache items are read with one
    // statement per table for all rows. Before (one entity at a time) each
    // more teaser cost about 15 statements (page 0: ~130 more than page 1).
    // The count of one page varies by a few statements from run to run
    // (page 1 measured 67 and 70), hence the margin.
    assert!(
        count <= second_count + 12,
        "10 teasers: {count} statements, 1 teaser: {second_count}"
    );
    // Follow-up 4 of the benchmark note: the persistent entity cache (the
    // node and its field definitions from `cache_entity`) and the request's config memo
    // (`rupal_config::ConfigMemo`). Before: /node 72, term 80, node 52
    // (after Follow-up 3); after: 51, 52, 26.
    assert!(count <= 60, "/node: {count} statements");
    assert!(term_count <= 60, "term page: {term_count} statements");
    assert!(node_count <= 30, "node page: {node_count} statements");
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The `cache_entity` rows of a site: (cid, serialized).
async fn entity_cache_rows(conn: &Connection) -> Vec<(String, i64)> {
    conn.fetch_all(
        "SELECT cid, serialized FROM {cache_entity} ORDER BY cid",
        &rupal_database::Args::new(),
    )
    .await
    .unwrap()
    .iter()
    .map(|r| {
        (
            r.get("cid").and_then(DbValue::to_php_string).unwrap(),
            r.get("serialized").and_then(DbValue::as_i64).unwrap(),
        )
    })
    .collect()
}

/// PHP's `Cache::invalidateTags()` on the shared `cachetags` table.
async fn invalidate_tag(conn: &Connection, tag: &str) {
    let args = rupal_database::args![":tag" => tag];
    let updated = conn
        .query(
            "UPDATE {cachetags} SET invalidations = invalidations + 1 WHERE tag = :tag",
            &args,
        )
        .await
        .unwrap();
    if updated.rows_affected == 0 {
        conn.query(
            "INSERT INTO {cachetags} (tag, invalidations) VALUES (:tag, 1)",
            &args,
        )
        .await
        .unwrap();
    }
}

/// The persistent entity cache: Rupal's
/// rows under its prefixed cache IDs in Rust format, never PHP's cache
/// IDs; a node page served from them is the same page; a Rupal save, PHP's
/// tag invalidation of the entity (`node:<id>`) and of `entity_field_info`
/// make the next request read the tables again.
#[tokio::test]
async fn persistent_entity_cache() {
    let dir = install("entity-cache");
    let (app, conn) = boot(&dir).await;
    let nid = save(
        &conn,
        "node",
        &[
            ("type", Value::str("article")),
            ("title", Value::str("Cached title")),
            ("uid", Value::Int(1)),
            ("status", Value::Int(1)),
        ],
        &[],
    )
    .await;
    let path = format!("/node/{nid}");
    let (status, first, first_count) = get(&app, &format!("{path}?a=1")).await;
    assert_eq!(status, 200);
    assert!(first.contains("Cached title"), "{first}");
    let rows = entity_cache_rows(&conn).await;
    let cid = format!("rupal:values:node:{nid}");
    assert!(rows.contains(&(cid.clone(), 2)), "{rows:?}");
    assert!(
        rows.contains(&("rupal:field_definitions:node".to_owned(), 2)),
        "{rows:?}"
    );
    assert!(
        rows.iter().all(|(c, _)| c.starts_with("rupal:")),
        "never PHP's cache IDs: {rows:?}"
    );
    // The same page from the persistent cache, with fewer statements.
    let (_, second, second_count) = get(&app, &format!("{path}?a=2")).await;
    // (The login form's destination has the query string.)
    assert_eq!(first.replace("a%3D1", ""), second.replace("a%3D2", ""));
    assert!(second_count < first_count, "{second_count} < {first_count}");

    // A Rupal save deletes the item (`resetCache([$id])`).
    let t = rupal_entity::entity_type::entity_type("node").unwrap();
    let storage = SqlContentEntityStorage::new(&conn, t).await.unwrap();
    let mut node = storage.load_entity(nid).await.unwrap().unwrap();
    node.set(
        "title",
        vec![item(&[("value", DbValue::Str("Saved title".into()))])],
    );
    let time = rupal_kernel::ManualTime::new(1_767_225_700);
    let ctx = SaveContext {
        time: &time,
        current_user: 1,
        default_langcode: "en",
    };
    storage.save(&mut node, &ctx).await.unwrap();
    assert!(
        !entity_cache_rows(&conn)
            .await
            .iter()
            .any(|(c, _)| *c == cid),
        "deleted on save"
    );
    let (_, page, _) = get(&app, &format!("{path}?a=3")).await;
    assert!(page.contains("Saved title"), "{page}");

    // PHP saves the node: it deletes only its own item, but invalidates the
    // node's cache tag, which Rupal's item carries.
    conn.query(
        "UPDATE {node_field_data} SET title = 'PHP title' WHERE nid = :nid",
        &rupal_database::args![":nid" => nid],
    )
    .await
    .unwrap();
    invalidate_tag(&conn, &format!("node:{nid}")).await;
    let (_, page, _) = get(&app, &format!("{path}?a=4")).await;
    assert!(page.contains("PHP title"), "{page}");

    // A field definition change (`entity_field_info`) invalidates the
    // field definitions and the entity items: the next request reads the
    // tables again.
    let (_, _, before) = get(&app, &format!("{path}?a=5")).await;
    invalidate_tag(&conn, "entity_field_info").await;
    let (_, page, after) = get(&app, &format!("{path}?a=6")).await;
    assert!(page.contains("PHP title"), "{page}");
    assert!(after > before, "read again: {after} > {before}");
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}
