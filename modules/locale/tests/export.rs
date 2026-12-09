//! `.po` export (`ExportForm`, `PoDatabaseReader`) on SQLite: the content
//! options pick the strings like PHP's `dbStringSelect()` conditions. The
//! byte comparison with PHP's download for the same options is the journey
//! `parity/journeys/locale-media/journey.py` (`export-*` scenarios).

#![allow(clippy::unwrap_used)]

use std::sync::Arc;

use rupal_database::{Connection, ConnectionOptions, args};
use rupal_module_locale::export::{self, ExportOptions};
use rupal_module_locale::import::{self, ImportOptions, LogSource};

const DE: &[u8] = include_bytes!("../../../parity/locale/de.po");

async fn site(dir: &tempfile::TempDir) -> Arc<Connection> {
    let url = format!(
        "sqlite://{}?mode=rwc",
        dir.path().join("l.sqlite").display()
    );
    let conn = Connection::connect(&url, ConnectionOptions::default())
        .await
        .unwrap();
    for sql in [
        "CREATE TABLE locales_source (lid INTEGER PRIMARY KEY AUTOINCREMENT, source BLOB NOT NULL, context TEXT NOT NULL DEFAULT '', version TEXT NOT NULL DEFAULT 'none')",
        "CREATE TABLE locales_target (lid INTEGER NOT NULL DEFAULT 0, translation BLOB NOT NULL, language TEXT NOT NULL DEFAULT '', customized INTEGER NOT NULL DEFAULT 0, PRIMARY KEY (language, lid))",
        "CREATE TABLE locales_location (lid INTEGER PRIMARY KEY AUTOINCREMENT, sid INTEGER NOT NULL, type TEXT NOT NULL DEFAULT '', name TEXT NOT NULL DEFAULT '', version TEXT NOT NULL DEFAULT 'none')",
    ] {
        conn.query(sql, &args![]).await.unwrap();
    }
    conn.create_table("key_value", &rupal_keyvalue::schema::key_value())
        .await
        .unwrap();
    conn.create_table("watchdog", &rupal_logger::watchdog_schema())
        .await
        .unwrap();
    conn.create_table(
        "cachetags",
        &rupal_cache::DatabaseCacheTagsChecksum::schema_definition(),
    )
    .await
    .unwrap();
    rupal_config::DatabaseStorage::new(&conn)
        .ensure_table()
        .await
        .unwrap();
    let conn = Arc::new(conn);
    // An untranslated source before the import, then de.po, then one
    // customized translation.
    import::import_po(
        &conn,
        "de.po",
        DE.to_vec(),
        &ImportOptions {
            langcode: "de".into(),
            customized: import::NOT_CUSTOMIZED,
            overwrite_not_customized: true,
            overwrite_customized: false,
        },
        &LogSource::default(),
        None,
    )
    .await
    .unwrap();
    conn.query(
        "INSERT INTO locales_source (source, context, version) VALUES ('Only a source', '', 'none')",
        &args![],
    )
    .await
    .unwrap();
    conn.query(
        "UPDATE locales_target SET customized = 1 WHERE translation = 'Titel'",
        &args![],
    )
    .await
    .unwrap();
    conn
}

fn msgids(po: &str) -> Vec<String> {
    po.lines()
        .filter_map(|l| l.strip_prefix("msgid \""))
        .map(|l| l.trim_end_matches('"').to_owned())
        .filter(|l| !l.is_empty())
        .collect()
}

fn opts(customized: bool, not_customized: bool, not_translated: bool) -> ExportOptions {
    ExportOptions {
        customized,
        not_customized,
        not_translated,
    }
}

#[tokio::test]
async fn content_options_select_like_php() {
    let dir = tempfile::tempdir().unwrap();
    let conn = site(&dir).await;
    let date = "2026-01-01 00:00+0000";
    let all = export::export_po(
        &conn,
        Some("de"),
        "German",
        "Rupal",
        ExportOptions::all(),
        date,
    )
    .await
    .unwrap()
    .unwrap();
    // The 12 imported strings of de.po (the empty and the unsafe items make
    // no source) and the extra one.
    assert_eq!(msgids(&all).len(), 13);
    assert!(all.starts_with("# German translation of Rupal\n#\nmsgid \"\"\nmsgstr \"\"\n"));
    assert!(all.contains("\"POT-Creation-Date: 2026-01-01 00:00+0000\\n\"\n"));
    assert!(all.contains(
        "msgid \"1 item\"\nmsgid_plural \"@count items\"\nmsgstr[0] \"1 Element\"\nmsgstr[1] \"@count Elemente\"\n"
    ));
    assert!(all.contains("msgctxt \"Long month name\"\nmsgid \"January\"\nmsgstr \"Januar\"\n"));
    assert!(all.contains("msgid \"Only a source\"\nmsgstr \"\"\n"));

    // Translated only (an inner join): de.po's 12 imported strings.
    let translated = export::read_items(&conn, Some("de"), opts(true, true, false))
        .await
        .unwrap();
    assert_eq!(translated.len(), 12);
    // Customized only, with untranslated strings (an outer join with
    // `customized IN (1) OR NULL`).
    let customized = export::read_items(&conn, Some("de"), opts(true, false, true))
        .await
        .unwrap();
    assert_eq!(customized.len(), 1 + 1);
    let customized_only = export::read_items(&conn, Some("de"), opts(true, false, false))
        .await
        .unwrap();
    assert_eq!(customized_only.len(), 1);
    let not_customized = export::read_items(&conn, Some("de"), opts(false, true, false))
        .await
        .unwrap();
    assert_eq!(not_customized.len(), 11);
    // Untranslated only (`translation IS NULL`).
    let untranslated = export::read_items(&conn, Some("de"), opts(false, false, true))
        .await
        .unwrap();
    assert_eq!(untranslated.len(), 1);

    // No option: the template of every source, without translations.
    let template = export::export_po(
        &conn,
        Some("de"),
        "",
        "Rupal",
        opts(false, false, false),
        date,
    )
    .await
    .unwrap()
    .unwrap();
    assert!(template.starts_with("# LANGUAGE translation of PROJECT\n"));
    assert_eq!(msgids(&template).len(), 13);
    assert!(!template.contains("msgstr \"Januar\""));
    let source_only = export::export_po(&conn, None, "", "Rupal", ExportOptions::all(), date)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(source_only, template);

    // Nothing to export.
    assert!(
        export::export_po(
            &conn,
            Some("fr"),
            "French",
            "Rupal",
            opts(true, true, false),
            date
        )
        .await
        .unwrap()
        .is_none()
    );
}
