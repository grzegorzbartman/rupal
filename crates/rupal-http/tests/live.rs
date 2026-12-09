//! The HTTP pipeline on the PHP reference site's database (MySQL).
//!
//! Runs when `RUPAL_TEST_MYSQL_URL` is set (docs/guides/session-auth.md has
//! the command that finds the published port). `RUPAL_TEST_DOCROOT`
//! (default `/home/dev/rupal-ref/web`) gives the static files and the
//! `*.routing.yml` files. The test only reads the site, except one
//! `sessions` row of its own debug login, which the logout deletes.

// Integration test helpers may unwrap and panic.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use rupal_database::{Args, Connection, ConnectionOptions};
use rupal_http::{HttpSite, NOT_IMPLEMENTED_HEADER, SiteOptions};
use rupal_kernel::Settings;
use rupal_session::SessionOptions;
use std::sync::Arc;
use tower::ServiceExt;

async fn send(app: &axum::Router, uri: &str, cookie: Option<&str>) -> axum::response::Response {
    let mut req = Request::builder()
        .uri(uri)
        .header(header::HOST, "rupal-ref.ddev.site");
    if let Some(c) = cookie {
        req = req.header(header::COOKIE, c);
    }
    app.clone()
        .oneshot(req.body(Body::empty()).unwrap())
        .await
        .unwrap()
}

async fn session_count(conn: &Connection) -> i64 {
    conn.fetch_field("SELECT COUNT(*) FROM {sessions}", &Args::new())
        .await
        .unwrap()
        .and_then(|v| v.as_i64())
        .unwrap_or(0)
}

#[tokio::test]
async fn mysql_reference_site() {
    let Some(url) = rupal_test_support::env("RUPAL_TEST_MYSQL_URL") else {
        return;
    };
    let Some(docroot) = rupal_test_support::reference_docroot() else {
        return;
    };
    let conn = Arc::new(
        Connection::connect(&url, ConnectionOptions::default())
            .await
            .unwrap(),
    );
    let site = HttpSite::boot(
        Settings::default(),
        Arc::clone(&conn),
        SiteOptions {
            site_root: docroot.is_dir().then_some(docroot.clone()),
            debug_login: true,
            session: Some(SessionOptions {
                gc_probability: 0,
                ..SessionOptions::default()
            }),
            ..SiteOptions::default()
        },
    )
    .await
    .unwrap();
    // Standard profile: static YAML of 39 modules + attribute + entity routes.
    assert!(site.routes().len() > 150, "{} routes", site.routes().len());
    let app = Arc::new(site).router();

    // Anonymous: the front page (/admin/welcome) and /admin are 403, a
    // missing node is 404, the login page has no controller in this test binary
    // (modules/user is not linked; its live test is modules/user/tests/live_login.rs).
    assert_eq!(send(&app, "/", None).await.status(), StatusCode::FORBIDDEN);
    assert_eq!(
        send(&app, "/admin", None).await.status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        send(&app, "/node/999999", None).await.status(),
        StatusCode::NOT_FOUND
    );
    let r = send(&app, "/user/login", None).await;
    assert_eq!(r.status(), StatusCode::NOT_IMPLEMENTED);
    assert_eq!(r.headers()[NOT_IMPLEMENTED_HEADER], "user.login");
    if docroot.is_dir() {
        let r = send(&app, "/core/misc/drupal.js", None).await;
        assert_eq!(r.status(), StatusCode::OK);
        assert_eq!(r.headers()[header::CONTENT_TYPE], "text/javascript");
        assert_eq!(
            send(&app, "/core/core.services.yml", None).await.status(),
            StatusCode::FORBIDDEN
        );
    }

    // admin through a Rupal session row; the logout removes it.
    let before = session_count(&conn).await;
    let r = send(&app, "/_rupal/debug/login?name=admin", None).await;
    assert_eq!(r.status(), StatusCode::OK);
    let cookie = r.headers()[header::SET_COOKIE]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned();
    // PHP's cookie name for http://rupal-ref.ddev.site (session-auth guide).
    assert!(
        cookie.starts_with("SESS2d2a60a61c691c2c9a9329fbdaf99d30="),
        "{cookie}"
    );
    assert_eq!(session_count(&conn).await, before + 1);
    let r = send(&app, "/admin", Some(&cookie)).await;
    assert_eq!(r.status(), StatusCode::NOT_IMPLEMENTED);
    assert_eq!(r.headers()[NOT_IMPLEMENTED_HEADER], "system.admin");
    let r = send(&app, "/user/login", Some(&cookie)).await;
    assert_eq!(r.status(), StatusCode::FOUND);
    assert_eq!(
        r.headers()[header::LOCATION],
        "http://rupal-ref.ddev.site/user/1"
    );
    let r = send(&app, "/_rupal/debug/logout", Some(&cookie)).await;
    assert_eq!(r.status(), StatusCode::OK);
    assert_eq!(session_count(&conn).await, before);

    // This test sends `Host: rupal-ref.ddev.site`, so Rupal's page cache
    // rows have the cids of the PHP site: PHP would read them as a miss with
    // an `unserialize()` warning. Remove Rupal's rows.
    for table in [
        "{cache_page}",
        "{cache_dynamic_page_cache}",
        "{cache_render}",
    ] {
        let _ = conn
            .query(
                &format!("DELETE FROM {table} WHERE [serialized] = 2"),
                &Args::new(),
            )
            .await;
    }
}
