//! The updatedb batch on SQLite: `#finished` sandbox passes, the
//! `system.schema` / `post_update` / maintenance mode rows in PHP format, and
//! the abort rules (a failed update stops its dependents and all post
//! updates; a NotImplemented body fails loudly).

// Test helpers unwrap fixture data.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;

// The config schema declarations of `system`.
use rupal_module_system as _;
use std::sync::atomic::{AtomicUsize, Ordering};

use rupal_config::{ConfigFactory, DatabaseStorage};
use rupal_database::{Args, Connection, ConnectionOptions};
use rupal_php_compat::{PhpArray, Value};
use rupal_update::bookkeeping::{PhpKeyValue, PostUpdateStore, SchemaStore};
use rupal_update::updatedb::{Site, UpdateDbOptions, status, updatedb};
use rupal_update::{Body, HookUpdateN, PostUpdate, Registry, UpdateContext, UpdateFuture};

static PASSES: AtomicUsize = AtomicUsize::new(0);
static POST_PASSES: AtomicUsize = AtomicUsize::new(0);

/// Three passes: `#finished` 1/3, 2/3, then 1 (counter in the sandbox).
fn testmod_update_9001<'a>(ctx: &'a mut UpdateContext<'_>) -> UpdateFuture<'a> {
    Box::pin(async move {
        PASSES.fetch_add(1, Ordering::SeqCst);
        let n = ctx
            .sandbox
            .data
            .get("n")
            .and_then(Value::as_int)
            .unwrap_or(0)
            + 1;
        ctx.sandbox.data.insert("n", Value::Int(n));
        ctx.sandbox.finished = Some(n as f64 / 3.0);
        Ok((n == 3).then(|| "done in 3".to_owned()))
    })
}

fn testmod_post_update_a<'a>(ctx: &'a mut UpdateContext<'_>) -> UpdateFuture<'a> {
    Box::pin(async move {
        POST_PASSES.fetch_add(1, Ordering::SeqCst);
        let n = ctx
            .sandbox
            .data
            .get("n")
            .and_then(Value::as_int)
            .unwrap_or(0)
            + 1;
        ctx.sandbox.data.insert("n", Value::Int(n));
        ctx.sandbox.finished = Some(if n < 2 { 0.5 } else { 1.0 });
        Ok(None)
    })
}

fn leak<T>(v: T) -> &'static T {
    Box::leak(Box::new(v))
}

/// The test module, declared like a module crate outside core does.
const TESTMOD: rupal_extension::Extension = rupal_extension::Extension::new(
    "testmod",
    rupal_extension::ExtensionKind::Module,
    rupal_extension::ExtensionPath::Root("modules/testmod"),
    &[
        ("name", rupal_extension::Val::Str("testmod")),
        ("type", rupal_extension::Val::Str("module")),
    ],
);
rupal_extension::register!(TESTMOD);

async fn site(dir: &tempfile::TempDir) -> Site {
    // The config schema registry (13.3) still reads `<root>/core`.
    std::fs::create_dir_all(dir.path().join("core")).unwrap();
    let url = format!(
        "sqlite://{}?mode=rwc",
        dir.path().join("u.sqlite").display()
    );
    let conn = Connection::connect(&url, ConnectionOptions::default())
        .await
        .unwrap();
    conn.create_table("key_value", &rupal_keyvalue::schema::key_value())
        .await
        .unwrap();
    let storage = DatabaseStorage::new(&conn);
    storage.ensure_table().await.unwrap();
    let factory = ConfigFactory::new(&storage);
    let mut ext = factory.get_editable("core.extension").await.unwrap();
    let mut modules = PhpArray::new();
    modules.insert("system", Value::Int(0));
    modules.insert("testmod", Value::Int(0));
    ext.set("module", Value::Array(modules)).unwrap();
    ext.set("theme", Value::Array(PhpArray::new())).unwrap();
    ext.save().await.unwrap();
    let schema = SchemaStore::new(&conn);
    schema.set_installed_version("system", 12002).await.unwrap();
    schema.set_installed_version("testmod", 9000).await.unwrap();
    Site {
        conn: Arc::new(conn),
        settings: Default::default(),
    }
}

async fn raw(conn: &Connection, collection: &str, name: &str) -> Option<String> {
    let mut args = Args::new();
    args.add(":c", collection);
    args.add(":n", name);
    conn.fetch_field(
        "SELECT value FROM {key_value} WHERE collection = :c AND name = :n",
        &args,
    )
    .await
    .unwrap()
    .and_then(|v| v.to_php_string())
}

#[tokio::test]
async fn batch_passes_and_php_rows() {
    let dir = tempfile::tempdir().unwrap();
    let site = site(&dir).await;
    let registry = Registry::from_parts(
        [leak(HookUpdateN {
            module: "testmod",
            number: 9001,
            description: "Batch.",
            body: Body::Ported(testmod_update_9001),
        })],
        [leak(PostUpdate {
            extension: "testmod",
            name: "a",
            description: "A.",
            body: Body::Ported(testmod_post_update_a),
        })],
        [],
        [],
        [],
    )
    .unwrap();
    let st = status(&site, &registry).await.unwrap();
    assert_eq!(st.rows.len(), 2);
    assert_eq!(st.rows[0].description, "9001 - Batch.");
    let report = updatedb(&site, &registry, UpdateDbOptions::default())
        .await
        .unwrap();
    assert!(report.success, "{:?}", report.log);
    assert_eq!(PASSES.load(Ordering::SeqCst), 3);
    assert_eq!(POST_PASSES.load(Ordering::SeqCst), 2);
    assert!(report.log.iter().any(|l| l.text == "done in 3"));
    let conn = &site.conn;
    assert_eq!(
        raw(conn, "system.schema", "testmod").await.as_deref(),
        Some("i:9001;")
    );
    assert_eq!(
        raw(conn, "post_update", "existing_updates")
            .await
            .as_deref(),
        Some("a:1:{i:0;s:21:\"testmod_post_update_a\";}")
    );
    assert_eq!(
        raw(conn, "state", "system.maintenance_mode")
            .await
            .as_deref(),
        Some("b:0;")
    );
    assert!(status(&site, &registry).await.unwrap().rows.is_empty());
}

#[tokio::test]
async fn failure_aborts_dependents_and_post_updates() {
    let dir = tempfile::tempdir().unwrap();
    let site = site(&dir).await;
    let registry = Registry::from_parts(
        [
            leak(HookUpdateN {
                module: "testmod",
                number: 9001,
                description: "Not ported.",
                body: Body::NotImplemented,
            }),
            leak(HookUpdateN {
                module: "testmod",
                number: 9002,
                description: "After.",
                body: Body::NotImplemented,
            }),
        ],
        [leak(PostUpdate {
            extension: "testmod",
            name: "b",
            description: "B.",
            body: Body::NotImplemented,
        })],
        [],
        [],
        [],
    )
    .unwrap();
    let report = updatedb(&site, &registry, UpdateDbOptions::default())
        .await
        .unwrap();
    assert!(!report.success);
    assert_eq!(report.aborted, ["testmod_update_9001"]);
    assert!(report.log.iter().any(|l| {
        l.text
            .contains("not implemented in Rupal: testmod_update_9001()")
    }));
    // The first update's version minus one is recorded before the batch, as drush does.
    assert_eq!(
        SchemaStore::new(&site.conn)
            .installed_version("testmod")
            .await
            .unwrap(),
        9000
    );
    assert!(
        PostUpdateStore::new(&site.conn)
            .existing_updates()
            .await
            .unwrap()
            .is_empty()
    );
    let state = PhpKeyValue::new(&site.conn, "state");
    assert_eq!(
        state.get("system.maintenance_mode").await.unwrap(),
        Some(Value::Bool(false))
    );
}
