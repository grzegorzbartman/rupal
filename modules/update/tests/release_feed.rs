//! The Rupal release feed: the project `rupal`
//! fetched from `$settings['rupal_release_feed_url']`, in the drupal.org
//! release history format, calculated like any other project.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use rupal_module_update::calculator::{
    ServerProjectInfo, UpdateProject, process_project_info, update_project_status,
};
use rupal_module_update::projects::{RUPAL_VERSION, add_rupal_project};
use rupal_module_update::{NOT_CURRENT, xml::parse_xml};
use rupal_php_compat::{PhpArray, Value};

fn text(v: Option<&Value>) -> String {
    v.and_then(Value::as_str).unwrap_or_default().to_owned()
}

#[test]
fn rupal_project_uses_the_feed_as_status_url() {
    let mut projects = PhpArray::new();
    add_rupal_project(&mut projects, "http://feed.example/release-history/");
    let p = projects.get("rupal").and_then(Value::as_array).unwrap();
    assert_eq!(text(p.get("project_type")), "core");
    let info = p.get("info").and_then(Value::as_array).unwrap();
    assert_eq!(
        text(info.get("project status url")),
        "http://feed.example/release-history"
    );
    assert_eq!(text(info.get("version")), RUPAL_VERSION);
}

#[test]
fn feed_fixture_recommends_the_newer_release() {
    let raw = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/release-history/rupal/rupal.xml"
    ))
    .unwrap();
    let available = parse_xml(&raw).unwrap();
    assert_eq!(text(available.get("short_name")), "rupal");

    let mut projects = PhpArray::new();
    add_rupal_project(&mut projects, "http://feed.example");
    // The installed version is the workspace version; pin it to the
    // fixture's oldest release.
    if let Some(Value::Array(p)) = projects.get_mut("rupal")
        && let Some(Value::Array(info)) = p.get_mut("info")
    {
        info.insert("version", Value::str("0.0.1"));
    }
    process_project_info(&mut projects);
    let p = projects.get("rupal").and_then(Value::as_array).unwrap();
    let done = update_project_status(
        UpdateProject::from_array(p),
        &ServerProjectInfo::from_array(&available),
    )
    .to_array();
    assert_eq!(done.get("status"), Some(&Value::Int(NOT_CURRENT)));
    assert_eq!(text(done.get("recommended")), "0.1.0");
    assert_eq!(text(done.get("existing_version")), "0.0.1");
}

/// The workspace version is a version that Drupal's `ExtensionVersion`
/// reads, so the report can compare it.
#[test]
fn workspace_version_is_an_extension_version() {
    use rupal_module_update::version::ExtensionVersion;
    assert!(ExtensionVersion::from_version_string(RUPAL_VERSION).is_some());
    assert!(ExtensionVersion::from_version_string("0.1.0-alpha1").is_some());
    assert!(ExtensionVersion::from_version_string("0.2.0-dev").is_some());
    // Refused by Drupal, so refused by the release grammar too.
    assert!(ExtensionVersion::from_version_string("0.1.0-dev.1").is_none());
    assert!(ExtensionVersion::from_version_string("0.1.0+drupal.12.0.0-rc1").is_none());
}
