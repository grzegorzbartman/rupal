//! File operations on a temporary Drupal root: copy, move, saveData,
//! delete, deleteRecursive, prepareDirectory, tempnam, chmod, realpath
//! containment, and the services.

// Integration test helpers may unwrap and panic.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use rupal_file::{
    FileError, FileExists, FileSystem, FileSystemService, PrepareDirectory, StreamWrapperManager,
    StreamWrapperManagerService, StreamWrapperType,
};
use rupal_kernel::{CoreExtension, Kernel, Settings};
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::Arc;

struct Root(PathBuf);

impl Drop for Root {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn setup(name: &str, private: bool) -> (Root, FileSystem) {
    let root = std::env::temp_dir().join(format!("rupal-file-b-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("sites/default/files")).unwrap();
    std::fs::create_dir_all(root.join("tmp")).unwrap();
    let mut settings = Settings {
        file_temp_path: Some(root.join("tmp")),
        ..Settings::default()
    };
    if private {
        std::fs::create_dir_all(root.join("private")).unwrap();
        settings.file_private_path = Some("private".into());
    }
    let wrappers = Arc::new(StreamWrapperManager::from_settings(&settings, &root));
    let fs = FileSystem::new(wrappers, &settings);
    (Root(root), fs)
}

fn mode(path: &std::path::Path) -> u32 {
    std::fs::metadata(path).unwrap().permissions().mode() & 0o777
}

#[test]
fn save_copy_move_and_rename() {
    let (root, fs) = setup("ops", false);
    let files = root.0.join("sites/default/files");
    let uri = fs.save_data(b"one", "public://a/b.txt", FileExists::Rename);
    // The directory does not exist and saveData() does not create it.
    assert!(
        matches!(uri, Err(FileError::DirectoryNotReady(_))),
        "{uri:?}"
    );
    let mut dir = "public://a".to_owned();
    assert!(fs.prepare_directory(&mut dir, PrepareDirectory::CREATE_DIRECTORY));
    assert_eq!(mode(&files.join("a")), 0o775);
    let uri = fs
        .save_data(b"one", "public://a/b.txt", FileExists::Rename)
        .unwrap();
    assert_eq!(uri, "public://a/b.txt");
    assert_eq!(mode(&files.join("a/b.txt")), 0o664);
    let second = fs
        .save_data(b"two", "public://a/b.txt", FileExists::Rename)
        .unwrap();
    assert_eq!(second, "public://a/b_0.txt");
    let err = fs
        .save_data(b"x", "public://a/b.txt", FileExists::Error)
        .unwrap_err();
    assert!(matches!(err, FileError::Exists(_)), "{err}");
    fs.save_data(b"three", "public://a/b.txt", FileExists::Replace)
        .unwrap();
    assert_eq!(std::fs::read(files.join("a/b.txt")).unwrap(), b"three");
    // The temporary files of the two failed calls stay (PHP does the same:
    // saveData() does not delete them when move() throws).
    assert_eq!(std::fs::read_dir(root.0.join("tmp")).unwrap().count(), 2);

    // Copy into a directory keeps the name; copy onto itself fails.
    let copied = fs
        .copy("public://a/b.txt", "public://", FileExists::Rename)
        .unwrap();
    assert_eq!(copied, "public://b.txt");
    let err = fs
        .copy("public://b.txt", "public://b.txt", FileExists::Replace)
        .unwrap_err();
    assert_eq!(
        err.to_string(),
        "File 'public://b.txt' could not be copied because it would overwrite itself."
    );
    let moved = fs
        .move_file("public://b.txt", "temporary://c.txt", FileExists::Rename)
        .unwrap();
    assert_eq!(moved, "temporary://c.txt");
    assert!(!files.join("b.txt").exists());
    assert_eq!(std::fs::read(root.0.join("tmp/c.txt")).unwrap(), b"three");
    let err = fs
        .copy("public://missing.txt", "public://x.txt", FileExists::Rename)
        .unwrap_err();
    assert!(matches!(err, FileError::NotExists(_)), "{err}");
    assert_eq!(err.php_class(), "FileNotExistsException");
}

#[test]
fn delete_and_delete_recursive() {
    let (root, fs) = setup("del", false);
    let files = root.0.join("sites/default/files");
    std::fs::create_dir_all(files.join("t/u")).unwrap();
    std::fs::write(files.join("t/u/f.txt"), "x").unwrap();
    std::fs::write(files.join("t/g.txt"), "x").unwrap();
    let outside = root.0.join("outside.txt");
    std::fs::write(&outside, "keep").unwrap();
    std::os::unix::fs::symlink(&outside, files.join("t/link")).unwrap();
    let err = fs.delete("public://t").unwrap_err();
    assert!(matches!(err, FileError::NotRegularFile(_)));
    fs.delete("public://t/g.txt").unwrap();
    fs.delete("public://t/g.txt").unwrap(); // a missing file is success
    let mut seen = Vec::new();
    assert!(
        fs.delete_recursive("public://t", &mut |p| seen.push(p.to_owned()))
            .unwrap()
    );
    assert!(!files.join("t").exists());
    // The link was deleted, not followed.
    assert_eq!(std::fs::read(&outside).unwrap(), b"keep");
    assert_eq!(seen.len(), 4, "{seen:?}");
    assert!(seen[0].ends_with("sites/default/files/t"));
}

#[test]
fn realpath_stays_inside_the_wrapper_directory() {
    let (root, fs) = setup("real", true);
    let files = std::fs::canonicalize(root.0.join("sites/default/files")).unwrap();
    assert_eq!(fs.realpath("public://new.txt"), Some(files.join("new.txt")));
    assert_eq!(fs.realpath("public://../x"), None);
    assert_eq!(fs.realpath("unknown://x"), None);
    // A link from public files into the private directory is refused.
    std::os::unix::fs::symlink(root.0.join("private"), files.join("p")).unwrap();
    assert_eq!(fs.realpath("public://p/secret.txt"), None);
    assert!(fs.realpath("private://secret.txt").is_some());
    let w = fs.stream_wrappers();
    let visible: Vec<&str> = w
        .get_wrappers(StreamWrapperType::WRITE_VISIBLE)
        .iter()
        .map(|w| w.scheme.as_str())
        .collect();
    assert_eq!(visible, ["public", "private"]);
    assert_eq!(w.get_wrappers(StreamWrapperType::ALL).len(), 4);
}

#[test]
fn tempnam_chmod_and_prepare_directory() {
    let (root, fs) = setup("tmp", false);
    let name = fs.tempnam("temporary://", "file").unwrap();
    assert!(name.starts_with("temporary://file"), "{name}");
    assert_eq!(name.len(), "temporary://file".len() + 19);
    let local = fs.realpath(&name).unwrap();
    assert_eq!(mode(&local), 0o600);
    assert!(fs.chmod(&name, None));
    assert_eq!(mode(&local), 0o664);
    assert!(fs.chmod(&name, Some(0o640)));
    assert_eq!(mode(&local), 0o640);
    // A read-only directory is made writable with MODIFY_PERMISSIONS.
    let ro = root.0.join("sites/default/files/ro");
    std::fs::create_dir(&ro).unwrap();
    std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(0o555)).unwrap();
    let mut dir = "public://ro".to_owned();
    assert!(!fs.prepare_directory(&mut dir, PrepareDirectory::NONE));
    assert!(fs.prepare_directory(&mut dir, PrepareDirectory::MODIFY_PERMISSIONS));
    assert_eq!(mode(&ro), 0o775);
    // A path loses its trailing slashes.
    let mut path = format!("{}/x/y//", root.0.display());
    assert!(fs.prepare_directory(
        &mut path,
        PrepareDirectory::CREATE_DIRECTORY | PrepareDirectory::MODIFY_PERMISSIONS
    ));
    assert!(path.ends_with("/x/y"));
    assert_eq!(mode(&root.0.join("x")), 0o775);
}

#[test]
fn services_are_registered_in_core() {
    let settings = Settings {
        file_chmod_file: Some(0o600),
        ..Settings::default()
    };
    let kernel = Kernel::boot_with_settings(CoreExtension::default(), Arc::new(settings)).unwrap();
    let snapshot = kernel.snapshot();
    let services = snapshot.services();
    let wrappers = services.get::<StreamWrapperManagerService>().unwrap();
    assert!(wrappers.is_valid_uri("public://x"));
    assert!(!wrappers.is_valid_uri("private://x"));
    let fs = services.get::<FileSystemService>().unwrap();
    assert!(fs.stream_wrappers().is_valid_uri("temporary://x"));
}
