//! `rupal core:route` on a `minimal` site on SQLite: the route table that
//! `rupal serve` builds, as JSON (the input of the phase 13 exit crawl,
//! `scripts/rupal-ui/route-crawl.js`) and as a table. No Drupal file is read.

// Test helpers unwrap fixture data.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::process::Command;

#[test]
fn core_route_lists_the_site_routes() {
    let dir = std::env::temp_dir().join(format!("rupal-core-route-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("files")).unwrap();
    let settings = dir.join("settings.toml");
    std::fs::write(
        &settings,
        format!(
            "hash_salt = \"core-route-test-salt-0123456789abcdef\"\nfile_public_path = \"{0}/files\"\n\n[databases.default.default]\ndriver = \"sqlite\"\ndatabase = \"{0}/db.sqlite\"\n",
            dir.display()
        ),
    )
    .unwrap();
    let rupal = |args: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_rupal"))
            .arg("--settings")
            .arg(&settings)
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap()
    };
    rupal(&["site:install", "minimal", "--account-pass", "admin"]);

    let routes: serde_json::Value =
        serde_json::from_str(&rupal(&["core:route", "--format", "json"])).unwrap();
    let routes = routes.as_array().unwrap();
    let find = |name: &str| {
        routes
            .iter()
            .find(|r| r["name"] == name)
            .unwrap_or_else(|| panic!("route {name}"))
    };
    let login = find("user.login");
    assert_eq!(login["path"], "/user/login");
    assert_eq!(login["module"], "user");
    assert_eq!(login["handler"], "form");
    let user = find("entity.user.canonical");
    assert_eq!(user["variables"], serde_json::json!(["user"]));
    assert_eq!(user["handler"], "entity_view");
    let admin = find("system.admin");
    assert_eq!(admin["handler"], "controller");
    assert_eq!(
        admin["requirements"]["_permission"],
        "access administration pages"
    );
    // A module that minimal does not install has no routes.
    assert!(routes.iter().any(|r| r["module"] == "node"));
    assert!(routes.iter().all(|r| r["module"] != "views"));

    let table = rupal(&["core:route"]);
    assert!(
        table
            .lines()
            .any(|l| l == "user.login GET|POST /user/login"),
        "{table}"
    );
    assert_eq!(table.lines().count(), routes.len());
    let _ = std::fs::remove_dir_all(&dir);
}
