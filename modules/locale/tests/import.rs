//! `.po` import and lookup on SQLite. The `.po` files
//! are parity/locale's; the plural formula state is PHP's bytes after
//! `drush locale:import de` and `pl` on the scratch site
//! (`tests/fixtures/formulae.php-serialized`). The full row comparison with
//! PHP is `parity/locale/import_check.sh`.

#![allow(clippy::unwrap_used)]

use std::sync::Arc;

use rupal_database::{Connection, ConnectionOptions, args};
use rupal_module_locale::import::{self, ImportOptions, LogSource};
use rupal_string_translation::{StringTranslator, TranslationManager};

const DE: &[u8] = include_bytes!("../../../parity/locale/de.po");
const PL: &[u8] = include_bytes!("../../../parity/locale/pl.po");
const FORMULAE: &[u8] = include_bytes!("fixtures/formulae.php-serialized");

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
    Arc::new(conn)
}

fn options(langcode: &str) -> ImportOptions {
    ImportOptions {
        langcode: langcode.into(),
        customized: import::NOT_CUSTOMIZED,
        overwrite_not_customized: true,
        overwrite_customized: false,
    }
}

#[tokio::test]
async fn import_then_translate() {
    let dir = tempfile::tempdir().unwrap();
    let conn = site(&dir).await;
    let log = LogSource::default();
    let de = import::import_po(&conn, "de.po", DE.to_vec(), &options("de"), &log, None)
        .await
        .unwrap();
    assert_eq!(
        (de.additions, de.updates, de.deletes, de.skips),
        (12, 0, 0, 1)
    );
    let pl = import::import_po(&conn, "pl.po", PL.to_vec(), &options("pl"), &log, None)
        .await
        .unwrap();
    // `Log in`, `Reset your password`, ... share the source rows of de.po.
    assert_eq!((pl.additions, pl.skips), (9, 0));
    let sources = conn
        .fetch_field("SELECT COUNT(*) FROM {locales_source}", &args![])
        .await
        .unwrap()
        .and_then(|v| v.as_i64());
    assert_eq!(sources, Some(15));
    // locale.translation.formulae: PHP's bytes.
    let state = conn
        .fetch_field(
            "SELECT value FROM {key_value} WHERE collection = 'state' AND name = 'locale.translation.formulae'",
            &args![],
        )
        .await
        .unwrap()
        .unwrap();
    let bytes = match state {
        rupal_database::Value::Bytes(b) => b,
        rupal_database::Value::Str(s) => s.into_bytes(),
        other => panic!("{other:?}"),
    };
    assert_eq!(
        String::from_utf8_lossy(&bytes),
        String::from_utf8_lossy(FORMULAE)
    );
    // The skipped string is logged as an error, then the summary rows.
    let messages: Vec<String> = conn
        .fetch_all("SELECT message FROM {watchdog} ORDER BY wid", &args![])
        .await
        .unwrap()
        .iter()
        .map(|r| r.get("message").and_then(|v| v.to_php_string()).unwrap())
        .collect();
    assert_eq!(
        messages,
        [
            "Import of string \"%string\" was skipped because of disallowed or malformed HTML.",
            "Translations imported: %number added, %update updated, %delete removed.",
            "@count disallowed HTML string(s) in files: @files.",
            "Translations imported: %number added, %update updated, %delete removed.",
        ]
    );

    let de = rupal_module_locale::load_translation(&conn, "de")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        de.get_string_translation("de", "Log in", "").as_deref(),
        Some("Anmelden")
    );
    assert_eq!(
        de.get_string_translation("de", "January", "Long month name")
            .as_deref(),
        Some("Januar")
    );
    assert_eq!(
        de.get_string_translation("de", "Not translated here", ""),
        None
    );
    assert_eq!(
        de.get_string_translation("de", "Unsafe <em>string</em>", ""),
        None
    );

    let pl = rupal_module_locale::load_translation(&conn, "pl")
        .await
        .unwrap()
        .unwrap();
    let manager = Arc::new(TranslationManager::new("pl", vec![pl], true));
    let _g = rupal_string_translation::enter_thread(Some(manager));
    let forms: Vec<String> = [1.0, 2.0, 5.0, 12.0, 22.0, 25.0]
        .iter()
        .map(|n| rupal_string_translation::format_plural(*n, "1 item", "@count items", "", None))
        .collect();
    assert_eq!(
        forms,
        [
            "1 element",
            "@count elementy",
            "@count elementów",
            "@count elementów",
            "@count elementy",
            "@count elementów"
        ]
    );
    // English is not translated without `translate_english`.
    assert!(
        rupal_module_locale::load_translation(&conn, "en")
            .await
            .unwrap()
            .is_none()
    );
}

#[tokio::test]
async fn reimport_overwrites_not_customized_and_deletes_emptied() {
    let dir = tempfile::tempdir().unwrap();
    let conn = site(&dir).await;
    let log = LogSource::default();
    import::import_po(&conn, "de.po", DE.to_vec(), &options("de"), &log, None)
        .await
        .unwrap();
    let again = import::import_po(&conn, "de.po", DE.to_vec(), &options("de"), &log, None)
        .await
        .unwrap();
    // PoDatabaseWriter: an existing not-customized translation is
    // overwritten (counted as an update) even when it is the same.
    assert_eq!((again.additions, again.updates, again.skips), (0, 12, 1));
    let emptied = b"msgid \"\"\nmsgstr \"\"\n\"Plural-Forms: nplurals=2; plural=(n!=1);\\n\"\n\nmsgid \"Log in\"\nmsgstr \"\"\n".to_vec();
    let r = import::import_po(&conn, "x.po", emptied, &options("de"), &log, None)
        .await
        .unwrap();
    assert_eq!(r.deletes, 1);
    let mut keep = options("de");
    keep.set_override("none");
    let r = import::import_po(&conn, "de.po", DE.to_vec(), &keep, &log, None)
        .await
        .unwrap();
    // `Log in` has no translation any more: added; the rest are kept.
    assert_eq!((r.additions, r.updates), (1, 0));
}
