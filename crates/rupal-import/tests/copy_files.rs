//! `--copy-files`: the public and a relative private
//! directory are copied keeping the URIs, `php/` is skipped, each copy is
//! checked by SHA-256, and every `file_managed` URI must resolve.
#![allow(clippy::panic)]

use rupal_database::{Args, Connection, ConnectionOptions};
use rupal_import::files::copy_files;
use rupal_kernel::Settings;
use std::path::PathBuf;

fn write(path: &std::path::Path, bytes: &[u8]) {
    if let Some(p) = path.parent() {
        std::fs::create_dir_all(p).unwrap_or_else(|e| panic!("{e}"));
    }
    std::fs::write(path, bytes).unwrap_or_else(|e| panic!("{e}"));
}

#[tokio::test]
async fn copies_public_and_private_files_keeping_uris() {
    let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
    let root = dir.path().join("php");
    let dest = dir.path().join("rupal");
    let public = root.join("sites/default/files");
    write(&public.join("a.txt"), b"alpha");
    write(&public.join("2026-12/b.jpg"), &[0xff, 0xd8, 0x00, 0x01]);
    write(&public.join("php/twig/x.php"), b"<?php // compiled");
    write(&root.join("private/secret.txt"), b"s");
    // An old modification time: the copy keeps it (Last-Modified).
    let old = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);
    std::fs::OpenOptions::new()
        .write(true)
        .open(root.join("private/secret.txt"))
        .and_then(|f| f.set_modified(old))
        .unwrap_or_else(|e| panic!("{e}"));

    let url = format!(
        "sqlite://{}?mode=rwc",
        dir.path().join("db.sqlite").display()
    );
    let conn = Connection::connect(&url, ConnectionOptions::default())
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    conn.query(
        "CREATE TABLE file_managed (fid INTEGER, uri TEXT)",
        &Args::default(),
    )
    .await
    .unwrap_or_else(|e| panic!("{e}"));
    conn.query(
        "INSERT INTO file_managed VALUES (1, 'public://a.txt'), (2, 'public://2026-12/b.jpg'), (3, 'private://secret.txt'), (4, 'public://gone.txt'), (5, 'temporary://t')",
        &Args::default(),
    )
    .await
    .unwrap_or_else(|e| panic!("{e}"));

    let settings = Settings {
        file_private_path: Some(PathBuf::from("private")),
        ..Settings::default()
    };
    let report = copy_files(&conn, &settings, None, &root, &dest)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(report.files, 3, "{report:?}");
    assert_eq!(report.skipped, 1, "php/ is not copied");
    assert_eq!(report.checksum_equal, 3);
    assert_eq!((report.managed_resolved, report.managed), (3, 4));
    assert_eq!(report.problems.len(), 1, "{:?}", report.problems);
    assert_eq!(report.problems[0].item, "public://gone.txt");
    assert_eq!(
        std::fs::read(dest.join("sites/default/files/2026-12/b.jpg")).unwrap_or_default(),
        [0xff, 0xd8, 0x00, 0x01]
    );
    assert!(dest.join("private/secret.txt").is_file());
    assert_eq!(
        std::fs::metadata(dest.join("private/secret.txt"))
            .and_then(|m| m.modified())
            .ok(),
        Some(old)
    );
    assert!(!dest.join("sites/default/files/php").exists());

    // Idempotent: the same manifest on a second run.
    let again = copy_files(&conn, &settings, None, &root, &dest)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(again.manifest_sha256, report.manifest_sha256);

    // The PHP site's own root is refused.
    assert!(
        copy_files(&conn, &settings, None, &root, &root)
            .await
            .is_err()
    );

    // A site directory's default public path is sites/<dir>/files.
    let (p, derived) = rupal_import::files::public_files_of(
        &Settings::default(),
        Some(&root.join("sites/example/settings.php")),
    );
    assert_eq!((p, derived), (PathBuf::from("sites/example/files"), true));
}
