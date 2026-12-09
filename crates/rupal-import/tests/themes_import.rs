//! The theme step of the import on a
//! small PHP-site database in SQLite: `system.theme` and the PHP blocks are
//! mapped to Rupal's themes, nothing of the PHP theme is changed, the
//! replaced values are kept in `state`, and a second run maps nothing.
#![allow(clippy::panic)]

use rupal_database::{Args, Connection, ConnectionOptions, Value as DbValue};
use rupal_import::themes::{BlockAction, ORIGINALS_STATE_KEY};
use rupal_import::{ApplyOptions, Inputs, apply, inspect};
use rupal_kernel::Settings;
use rupal_php_compat::{PhpArray, Value, serialize, unserialize};

fn arr(pairs: &[(&str, Value)]) -> Value {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    Value::Array(a)
}

fn list(items: &[&str]) -> Value {
    let mut a = PhpArray::new();
    for i in items {
        a.push(Value::str(i));
    }
    Value::Array(a)
}

async fn exec(conn: &Connection, sql: &str, args: &[(&str, DbValue)]) {
    let mut a = Args::new();
    for (k, v) in args {
        a.add(*k, v.clone());
    }
    conn.query(sql, &a)
        .await
        .unwrap_or_else(|e| panic!("{sql}: {e}"));
}

async fn config(conn: &Connection, name: &str, data: &Value) {
    exec(
        conn,
        "INSERT INTO config (collection, name, data) VALUES ('', :n, :d)",
        &[
            (":n", DbValue::Str(name.into())),
            (":d", DbValue::Bytes(serialize(data))),
        ],
    )
    .await;
}

async fn blocks(conn: &Connection) -> i64 {
    conn.fetch_field(
        "SELECT COUNT(*) FROM config WHERE name LIKE 'block.block.%'",
        &Args::new(),
    )
    .await
    .unwrap_or_else(|e| panic!("{e}"))
    .and_then(|v| v.as_i64())
    .unwrap_or(-1)
}

async fn read(conn: &Connection, name: &str) -> Option<Vec<u8>> {
    let mut a = Args::new();
    a.add(":n", name);
    match conn
        .fetch_field(
            "SELECT data FROM config WHERE collection = '' AND name = :n",
            &a,
        )
        .await
        .unwrap_or_else(|e| panic!("{e}"))
    {
        Some(DbValue::Bytes(b)) => Some(b),
        Some(DbValue::Str(s)) => Some(s.into_bytes()),
        _ => None,
    }
}

fn block(id: &str, region: &str, plugin: &str, weight: i64) -> Value {
    arr(&[
        ("uuid", Value::str(&format!("uuid-{id}"))),
        ("langcode", Value::str("en")),
        ("status", Value::Bool(true)),
        (
            "dependencies",
            arr(&[("module", list(&["system"])), ("theme", list(&["stark"]))]),
        ),
        ("id", Value::str(id)),
        ("theme", Value::str("stark")),
        ("region", Value::str(region)),
        ("weight", Value::Int(weight)),
        ("provider", Value::Null),
        ("plugin", Value::str(plugin)),
        (
            "settings",
            arr(&[
                ("id", Value::str(plugin)),
                ("label", Value::str(id)),
                ("label_display", Value::str("visible")),
                ("provider", Value::str("system")),
            ]),
        ),
        ("visibility", Value::Array(PhpArray::new())),
    ])
}

/// A minimal-like site on `stark` with a custom logo and three blocks.
async fn site(conn: &Connection) {
    for sql in [
        "CREATE TABLE config (collection TEXT, name TEXT, data BLOB, PRIMARY KEY (collection, name))",
        "CREATE TABLE key_value (collection TEXT, name TEXT, value BLOB, PRIMARY KEY (collection, name))",
        "CREATE TABLE cachetags (tag TEXT PRIMARY KEY, invalidations INTEGER)",
        "CREATE TABLE cache_config (cid TEXT PRIMARY KEY, data BLOB, expire INTEGER, created REAL, serialized INTEGER, tags TEXT, checksum TEXT)",
    ] {
        exec(conn, sql, &[]).await;
    }
    let ext = arr(&[
        (
            "module",
            arr(&[
                ("block", Value::Int(0)),
                ("system", Value::Int(0)),
                ("user", Value::Int(0)),
            ]),
        ),
        ("theme", arr(&[("stark", Value::Int(0))])),
        ("profile", Value::str("minimal")),
    ]);
    config(conn, "core.extension", &ext).await;
    config(
        conn,
        "system.theme",
        &arr(&[("admin", Value::str("")), ("default", Value::str("stark"))]),
    )
    .await;
    config(
        conn,
        "system.theme.global",
        &arr(&[(
            "logo",
            arr(&[("use_default", Value::Bool(true)), ("path", Value::str(""))]),
        )]),
    )
    .await;
    config(
        conn,
        "stark.settings",
        &arr(&[(
            "logo",
            arr(&[
                ("use_default", Value::Bool(false)),
                ("path", Value::str("public://logo.svg")),
            ]),
        )]),
    )
    .await;
    for menu in ["main", "account", "footer", "admin", "tools"] {
        config(
            conn,
            &format!("system.menu.{menu}"),
            &arr(&[("id", Value::str(menu))]),
        )
        .await;
    }
    for (id, region, plugin, weight) in [
        ("stark_branding", "header", "system_branding_block", 0),
        ("stark_tools", "sidebar_first", "system_menu_block:tools", 0),
        ("stark_odd", "nowhere", "system_powered_by_block", 4),
    ] {
        config(
            conn,
            &format!("block.block.{id}"),
            &block(id, region, plugin, weight),
        )
        .await;
    }
    exec(
        conn,
        "INSERT INTO key_value (collection, name, value) VALUES ('system.schema', 'system', :v)",
        &[(":v", DbValue::Bytes(b"i:12002;".to_vec()))],
    )
    .await;
}

#[tokio::test]
async fn maps_the_php_themes_to_rupal_themes() {
    let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
    let url = format!(
        "sqlite://{}?mode=rwc",
        dir.path().join("php.sqlite").display()
    );
    let conn = Connection::connect(&url, ConnectionOptions::default())
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    site(&conn).await;
    let mut settings = Settings::default();
    settings
        .apply_env([
            ("RUPAL_DATABASE_URL", url.as_str()),
            ("RUPAL_HASH_SALT", "salt"),
        ])
        .unwrap_or_else(|e| panic!("{e}"));
    let ported = |_: &str| true;
    let inputs = Inputs {
        settings: &settings,
        settings_file: None,
        app_root: None,
        ported: &ported,
        rupal_version: "test",
    };
    let stark_blocks_before = [
        read(&conn, "block.block.stark_branding").await,
        read(&conn, "block.block.stark_tools").await,
        read(&conn, "stark.settings").await,
    ];

    // --keep-php-format: nothing of the themes changes.
    let report = inspect(&conn, &inputs)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(report.themes.status, "planned");
    assert_eq!(report.themes.unknown_regions, ["stark:nowhere"]);
    let before = read(&conn, "system.theme").await;
    apply(&conn, &report, ApplyOptions { convert: false })
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(read(&conn, "system.theme").await, before);
    assert!(read(&conn, "block.block.rupal_front_tools").await.is_none());

    // The default import maps them.
    let steps = apply(&conn, &report, ApplyOptions::default())
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let step = steps
        .iter()
        .find(|s| s.step.starts_with("map the PHP themes"))
        .unwrap_or_else(|| panic!("{steps:?}"));
    assert!(
        step.detail
            .contains("system.theme stark/- -> rupal_front/rupal_admin"),
        "{step:?}"
    );
    let theme = unserialize(&read(&conn, "system.theme").await.unwrap_or_default())
        .unwrap_or_else(|e| panic!("{e}"));
    let get = |v: &Value, k: &str| {
        v.as_array()
            .and_then(|a| a.get(k))
            .and_then(Value::as_str)
            .map(str::to_owned)
    };
    assert_eq!(get(&theme, "default").as_deref(), Some("rupal_front"));
    assert_eq!(get(&theme, "admin").as_deref(), Some("rupal_admin"));
    let ext = String::from_utf8_lossy(&read(&conn, "core.extension").await.unwrap_or_default())
        .into_owned();
    for t in ["stark", "rupal_base", "rupal_front", "rupal_admin"] {
        assert!(ext.contains(&format!("\"{t}\";i:0;")), "{t} in {ext}");
    }
    // The PHP theme's config is byte-equal.
    let after = [
        read(&conn, "block.block.stark_branding").await,
        read(&conn, "block.block.stark_tools").await,
        read(&conn, "stark.settings").await,
    ];
    assert_eq!(after, stark_blocks_before);
    // Own blocks, copies of the uncovered PHP blocks, a covered branding.
    let tools = unserialize(
        &read(&conn, "block.block.rupal_front_tools")
            .await
            .unwrap_or_else(|| panic!("no rupal_front_tools")),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(get(&tools, "region").as_deref(), Some("sidebar"));
    assert_eq!(get(&tools, "theme").as_deref(), Some("rupal_front"));
    assert_ne!(get(&tools, "uuid").as_deref(), Some("uuid-stark_tools"));
    let admin_tools = unserialize(
        &read(&conn, "block.block.rupal_admin_tools")
            .await
            .unwrap_or_else(|| panic!("no rupal_admin_tools")),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(get(&admin_tools, "region").as_deref(), Some("content"));
    // `system_powered_by_block` is one of rupal_front's own: covered there,
    // copied into rupal_admin's `content` (unknown region).
    let m = &report.themes;
    let covered = m
        .blocks
        .iter()
        .find(|b| b.source == "block.block.stark_odd" && b.target_region.starts_with("rupal_front"))
        .unwrap_or_else(|| panic!("{m:#?}"));
    assert_eq!(covered.action, BlockAction::Covered);
    assert!(read(&conn, "block.block.rupal_admin_odd").await.is_some());
    assert!(
        read(&conn, "block.block.rupal_front_content")
            .await
            .is_some()
    );
    assert!(
        read(&conn, "block.block.rupal_admin_admin_menu")
            .await
            .is_some()
    );
    // The branding block of rupal_front shows the mapped logo.
    let branding = String::from_utf8_lossy(
        &read(&conn, "block.block.rupal_front_branding")
            .await
            .unwrap_or_default(),
    )
    .into_owned();
    assert!(
        branding.contains("s:13:\"use_site_logo\";b:1;"),
        "{branding}"
    );
    let global =
        String::from_utf8_lossy(&read(&conn, "system.theme.global").await.unwrap_or_default())
            .into_owned();
    assert!(global.contains("public://logo.svg"), "{global}");
    // The replaced values, in state.
    let mut a = Args::new();
    a.add(":n", ORIGINALS_STATE_KEY);
    let originals = conn
        .fetch_field(
            "SELECT value FROM key_value WHERE collection = 'state' AND name = :n",
            &a,
        )
        .await
        .unwrap_or_else(|e| panic!("{e}"))
        .and_then(|v| v.to_php_string())
        .unwrap_or_default();
    let json: serde_json::Value =
        serde_json::from_str(&originals).unwrap_or_else(|e| panic!("{e}: {originals}"));
    assert_eq!(json["system.theme"]["default"], "stark");
    assert_eq!(json["system.theme"]["admin"], "");
    assert_eq!(json["system.theme.global"]["logo"]["use_default"], true);

    // A second run maps nothing.
    let report2 = inspect(&conn, &inputs)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(report2.themes.status, "nothing to map");
    let n = blocks(&conn).await;
    let steps2 = apply(&conn, &report2, ApplyOptions::default())
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(
        !steps2
            .iter()
            .any(|s| s.step.starts_with("map the PHP themes")),
        "{steps2:?}"
    );
    assert_eq!(blocks(&conn).await, n);
}
