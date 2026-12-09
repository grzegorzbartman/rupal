//! Config archive parity (`tests/fixtures/archive/verify.sh` makes the
//! fixtures and checks a Rupal archive with PHP `ArchiveTar` live):
//! `php-config.tar.gz` is the archive of PHP `ConfigController::downloadExport()`
//! on the MySQL reference site, `drush-cex.tar.gz` the files of
//! `drush config:export` of the same site.

// Integration test helpers use unwrap.
#![allow(clippy::unwrap_used)]

use rupal_config::archive::{archive_path, import_archive, read_archive, write_archive};
use rupal_config::{DatabaseStorage, FileStorage, MemoryStorage, SyncStorage, export};
use rupal_database::{Connection, ConnectionOptions};
use rupal_php_compat::{PhpArray, Value};
use std::io::Read;
use std::path::{Path, PathBuf};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/archive")
        .join(name)
}

/// (path, bytes) of each file entry, in archive order.
fn entries(gz: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(gz));
    let mut out = Vec::new();
    for e in archive.entries().unwrap() {
        let mut e = e.unwrap();
        let path = e.path().unwrap().to_string_lossy().into_owned();
        let mut bytes = Vec::new();
        e.read_to_end(&mut bytes).unwrap();
        out.push((path.trim_start_matches("./").to_string(), bytes));
    }
    out
}

#[test]
fn rupal_archive_equals_php_archive() {
    let php = std::fs::read(fixture("php-config.tar.gz")).unwrap();
    let storage = read_archive(php.as_slice()).unwrap();
    assert_eq!(storage.len(), 126);
    let mut ours = Vec::new();
    write_archive(&storage, &mut ours).unwrap();
    let (want, got) = (entries(&php), entries(&ours));
    assert_eq!(
        got.iter().map(|(p, _)| p).collect::<Vec<_>>(),
        want.iter().map(|(p, _)| p).collect::<Vec<_>>(),
        "names and order"
    );
    for ((p, w), (_, g)) in want.iter().zip(&got) {
        assert_eq!(
            String::from_utf8_lossy(g),
            String::from_utf8_lossy(w),
            "{p}"
        );
    }
    // The PHP archive holds the same bytes as drush config:export.
    let mut cex = entries(&std::fs::read(fixture("drush-cex.tar.gz")).unwrap());
    let mut want = want;
    cex.sort();
    want.sort();
    assert_eq!(cex, want);
}

#[test]
fn collections_and_long_names_round_trip() {
    let mut storage = MemoryStorage::new();
    let mut data = PhpArray::new();
    data.insert("name", Value::str("Site FR"));
    let long = format!("rupal.{}", "x".repeat(150));
    storage
        .write("", "system.site", &Value::Array(data.clone()))
        .unwrap();
    storage
        .write("", &long, &Value::Array(data.clone()))
        .unwrap();
    storage
        .write("language.fr", "system.site", &Value::Array(data.clone()))
        .unwrap();
    storage
        .write("language.pt-br", "system.site", &Value::Array(data))
        .unwrap();
    let mut gz = Vec::new();
    assert_eq!(write_archive(&storage, &mut gz).unwrap(), 4);
    // verify.sh extracts this archive with PHP ArchiveTar.
    if let Ok(out) = std::env::var("RUPAL_TEST_ARCHIVE_OUT") {
        std::fs::write(out, &gz).unwrap();
    }
    let names: Vec<String> = entries(&gz).into_iter().map(|(p, _)| p).collect();
    assert_eq!(
        names,
        [
            format!("{long}.yml"),
            "system.site.yml".to_string(),
            "language/fr/system.site.yml".to_string(),
            "language/pt-br/system.site.yml".to_string(),
        ]
    );
    assert_eq!(archive_path("language.fr", "a.b"), "language/fr/a.b.yml");
    assert_eq!(read_archive(gz.as_slice()).unwrap(), storage);
}

#[tokio::test]
async fn import_archive_then_export_equals_drush() {
    let tmp = tempfile::tempdir().unwrap();
    let url = format!(
        "sqlite://{}?mode=rwc",
        tmp.path().join("c.sqlite").display()
    );
    let conn = Connection::connect(&url, ConnectionOptions::default())
        .await
        .unwrap();
    let active = DatabaseStorage::new(&conn);
    active.ensure_table().await.unwrap();
    let php = std::fs::read(fixture("php-config.tar.gz")).unwrap();
    let report = import_archive(php.as_slice(), &active).await.unwrap();
    assert_eq!(report.written.len(), 126);
    let out = tmp.path().join("sync");
    export(&active, &mut FileStorage::new(&out)).await.unwrap();
    for (path, want) in entries(&std::fs::read(fixture("drush-cex.tar.gz")).unwrap()) {
        let got = std::fs::read(out.join(&path)).unwrap();
        assert_eq!(
            String::from_utf8_lossy(&got),
            String::from_utf8_lossy(&want),
            "{path}"
        );
    }
}
