//! Error cases of libraries-override and libraries-extend that the PHP
//! fixtures do not cover (PHP throws, or recurses forever).

// Integration test helpers are not covered by `allow-unwrap-in-tests`.
#![allow(clippy::unwrap_used, clippy::panic)]

use std::path::PathBuf;

use rupal_asset::{
    ActiveTheme, AssetError, DiscoveryConfig, ExtensionList, LibraryDiscovery,
    LibraryDiscoveryParser, ThemeInfo,
};
use rupal_php_compat::Value;

/// A Drupal root in a temporary folder with `core/core.libraries.yml` and a
/// theme `t` whose info has `info_yml`.
fn discovery(name: &str, info_yml: &str) -> LibraryDiscovery {
    let root: PathBuf =
        std::env::temp_dir().join(format!("rupal-asset-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("core/themes/t")).unwrap();
    std::fs::write(
        root.join("core/core.libraries.yml"),
        "a:\n  js:\n    a.js: {}\nb:\n  js:\n    b.js: {}\n",
    )
    .unwrap();
    std::fs::write(
        root.join("core/themes/t/t.libraries.yml"),
        "x:\n  css:\n    theme:\n      x.css: {}\n",
    )
    .unwrap();
    let Value::Array(info) = rupal_yaml::decode(info_yml.as_bytes()).unwrap() else {
        panic!("info is not a map");
    };
    let theme = ThemeInfo {
        name: "t".to_owned(),
        path: "core/themes/t".to_owned(),
        info,
    };
    let mut extensions = ExtensionList::new();
    extensions.add_theme("t", "core/themes/t", true);
    let parser = LibraryDiscoveryParser::new(
        DiscoveryConfig::new(&root, "12.0.0-rc1"),
        extensions,
        ActiveTheme::new(&theme, &[]),
        vec![],
        vec![],
    );
    LibraryDiscovery::new(parser)
}

#[test]
fn override_with_missing_library_is_an_error() {
    let d = discovery("missing", "libraries-override:\n  core/a: t/nope\n");
    let err = d.libraries_by_extension("core").unwrap_err();
    assert_eq!(
        err.to_string(),
        "The specified library t/nope does not exist."
    );
    assert!(
        err.php_class()
            .ends_with("InvalidLibrariesOverrideSpecificationException")
    );
}

#[test]
fn whole_library_override_and_removal() {
    let d = discovery(
        "override",
        "libraries-override:\n  core/a: t/x\n  core/b: false\n",
    );
    let core = d.libraries_by_extension("core").unwrap();
    // core always has `components.all` (no components: no dependencies).
    assert_eq!(core.keys().collect::<Vec<_>>(), ["components.all", "a"]);
    assert!(core["components.all"].dependencies.is_empty());
    assert_eq!(core["a"].css[0].data, "core/themes/t/x.css");
}

#[test]
fn extend_within_the_same_extension_is_a_recursion_error() {
    // PHP: LibraryDiscoveryCollector::get('core') while building 'core'
    // recurses until the process dies.
    let d = discovery("recursion", "libraries-extend:\n  core/a:\n    - core/b\n");
    assert_eq!(
        d.libraries_by_extension("core").unwrap_err(),
        AssetError::Recursion("core".to_owned())
    );
}

#[test]
fn extend_with_non_string_or_missing_library_is_an_error() {
    let d = discovery("extend-int", "libraries-extend:\n  core/a:\n    - 5\n");
    assert_eq!(
        d.libraries_by_extension("core").unwrap_err().to_string(),
        "The libraries-extend specification for each library must be a list of strings."
    );
    let d = discovery(
        "extend-missing",
        "libraries-extend:\n  core/a:\n    - t/nope\n",
    );
    assert_eq!(
        d.libraries_by_extension("core").unwrap_err().to_string(),
        "The specified library \"t/nope\" does not exist."
    );
}

#[test]
fn drupal_settings_override_is_an_error() {
    let d = discovery(
        "settings",
        "libraries-override:\n  core/a:\n    drupalSettings:\n      foo: bar\n",
    );
    assert!(
        d.libraries_by_extension("core")
            .unwrap_err()
            .to_string()
            .starts_with("drupalSettings may not be overridden in libraries-override.")
    );
}
