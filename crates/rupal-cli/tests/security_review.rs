//! Regression tests of the security review (docs/security/review-2026-12.md).
//!
//! - S-02: `unsupported_modules()` (no database).
//! - S-03 (`RUPAL_SEC_ACCESS_MYSQL`, a copy of the access parity database
//!   `rupal_access_php`, crates/rupal-entity/tests/fixtures/access): the node
//!   edit form of `writer` (only `edit own page content`) has no author,
//!   authored-on and published widgets. Read-only except the debug login's
//!   `sessions` row, which the debug logout deletes.
//! - S-01, S-04 (`RUPAL_SEC_JSONAPI_MYSQL`, the JSON:API scratch database
//!   `jsonapi_scratch`): an injected short-form filter
//!   operator is a 400; the `roles` relationship of a user is a 403 for
//!   anonymous. The test deletes the Rupal cache rows it wrote
//!   (`serialized = 2`).
//!
//! Without the variables the live tests are skipped.

// Integration test helpers may unwrap and panic.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use axum::body::Body;
use axum::http::{Request, header};
use rupal_database::{Args, Connection, ConnectionOptions};
use std::sync::Arc;
use tower::ServiceExt;

rupal_kernel::link_modules!(
    rupal_module_big_pipe,
    rupal_module_contextual,
    rupal_module_block,
    rupal_module_field_ui,
    rupal_module_link,
    rupal_module_menu_link_content,
    rupal_module_menu_ui,
    rupal_module_navigation,
    rupal_module_filter,
    rupal_module_image,
    rupal_module_jsonapi,
    rupal_module_node,
    rupal_module_rupal_parity,
    rupal_module_system,
    rupal_module_user,
    rupal_module_views
);

#[test]
fn modules_that_are_neither_compiled_in_nor_core_are_unsupported() {
    // Core modules and profiles, and a core profile's own module, are declared core extensions; a
    // test module of core, a test module of a core profile and a contrib
    // module are not.
    let missing: Vec<String> = [
        "media",
        "standard",
        "demo_umami_content",
        "umami_test",
        "node_access_test",
        "content_access",
        "../modules/media",
    ]
    .iter()
    .map(|s| (*s).to_owned())
    .collect();
    assert_eq!(
        rupal_cli::unsupported_modules(&missing),
        [
            "umami_test",
            "node_access_test",
            "content_access",
            "../modules/media"
        ]
    );
    assert!(rupal_cli::unsupported_modules(&[]).is_empty());
}

async fn site(url: &str, debug_login: bool) -> (axum::Router, Arc<Connection>) {
    let conn = Arc::new(
        Connection::connect(url, ConnectionOptions::default())
            .await
            .unwrap(),
    );
    let settings = rupal_cli::load_settings(None).unwrap();
    let docroot = rupal_test_support::reference_docroot().expect("the reference site's docroot");
    let site = rupal_http::HttpSite::boot(
        settings,
        Arc::clone(&conn),
        rupal_http::SiteOptions {
            site_root: Some(docroot),
            debug_login,
            ..Default::default()
        },
    )
    .await
    .unwrap();
    (Arc::new(site).router(), conn)
}

async fn get(app: &axum::Router, uri: &str, cookie: Option<&str>) -> (u16, String, Vec<String>) {
    let mut req = Request::builder()
        .uri(uri)
        .header(header::HOST, "127.0.0.1");
    if let Some(c) = cookie {
        req = req.header(header::COOKIE, c);
    }
    let r = app
        .clone()
        .oneshot(req.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = r.status().as_u16();
    let cookies = r
        .headers()
        .get_all(header::SET_COOKIE)
        .iter()
        .map(|v| v.to_str().unwrap().split(';').next().unwrap().to_owned())
        .collect();
    let body = axum::body::to_bytes(r.into_body(), usize::MAX)
        .await
        .unwrap();
    (status, String::from_utf8_lossy(&body).into_owned(), cookies)
}

/// S-03: PHP sets `#access` of each widget to `$items->access('edit')`.
#[tokio::test]
async fn node_form_hides_administrative_fields() {
    let Some(url) = rupal_test_support::env("RUPAL_SEC_ACCESS_MYSQL") else {
        return;
    };
    let (app, _conn) = site(&url, true).await;
    let (_, _, cookies) = get(&app, "/_rupal/debug/login?name=writer", None).await;
    let cookie = cookies.first().unwrap().clone();
    let (status, body, _) = get(&app, "/node/6/edit", Some(&cookie)).await;
    get(&app, "/_rupal/debug/logout", Some(&cookie)).await;
    assert_eq!(status, 200);
    assert!(body.contains("name=\"title[0][value]\""));
    for name in [
        "uid[0][target_id]",
        "created[0][value][date]",
        "status[value]",
        "promote[value]",
        "sticky[value]",
    ] {
        assert!(
            !body.contains(&format!("name=\"{name}\"")),
            "{name} is editable by a user without administer nodes"
        );
    }
}

/// S-01 and S-04 on the JSON:API scratch site.
#[tokio::test]
async fn jsonapi_operator_and_relationship_access() {
    let Some(url) = rupal_test_support::env("RUPAL_SEC_JSONAPI_MYSQL") else {
        return;
    };
    let (app, conn) = site(&url, false).await;
    let admin_uuid = conn
        .fetch_field("SELECT uuid FROM {users} WHERE uid = 1", &Args::new())
        .await
        .unwrap()
        .and_then(|v| v.to_php_string())
        .unwrap();
    let nonce = std::process::id();
    let injected = get(
        &app,
        &format!(
            "/jsonapi/node/article?filter[title][value]=1&filter[title][operator]=IS%20NULL%20OR%201%20%3D&N={nonce}"
        ),
        None,
    )
    .await;
    let related = get(
        &app,
        &format!("/jsonapi/user/user/{admin_uuid}/roles?N={nonce}"),
        None,
    )
    .await;
    let relationship = get(
        &app,
        &format!("/jsonapi/user/user/{admin_uuid}/relationships/roles?N={nonce}"),
        None,
    )
    .await;
    let individual = get(
        &app,
        &format!("/jsonapi/user/user/{admin_uuid}?N={nonce}"),
        None,
    )
    .await;
    for bin in ["cache_page", "cache_dynamic_page_cache", "cache_render"] {
        let _ = conn
            .query(
                &format!("DELETE FROM {{{bin}}} WHERE serialized = 2"),
                &Args::new(),
            )
            .await;
    }
    assert_eq!(injected.0, 400, "{}", injected.1);
    assert!(
        injected
            .1
            .contains("operator is not allowed in a filter parameter")
    );
    assert_eq!(related.0, 403, "{}", related.1);
    assert!(related.1.contains("not allowed to view this relationship"));
    assert!(!related.1.contains("user_role"));
    assert_eq!(relationship.0, 403, "{}", relationship.1);
    assert_eq!(individual.0, 200, "{}", individual.1);
}
