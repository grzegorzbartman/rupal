//! The login flow through the real forms on the PHP reference site's
//! database (MySQL): `GET /user/login`, `POST /user/login` (303 with the
//! session cookie), the user page, `GET /user/logout` without a token (302
//! to the confirm form), the logout confirm form (303, the session row is
//! deleted).
//!
//! Runs when `RUPAL_TEST_MYSQL_URL` is set (docs/guides/modules/user.md);
//! `RUPAL_TEST_DOCROOT` defaults to `/home/dev/rupal-ref/web`, the admin
//! password `RUPAL_TEST_ADMIN_PASS` to `admin`. Writes: one `sessions` row
//! (deleted by the logout) and `users_field_data.login` of the admin (as a
//! PHP login does). No failed logins: they would write `flood` rows.

// Integration test helpers may unwrap and panic.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use rupal_database::{Args, Connection, ConnectionOptions};
use rupal_http::{HttpSite, SiteOptions};
use rupal_kernel::Settings;
use rupal_session::SessionOptions;
use std::sync::Arc;
use tower::ServiceExt;

// The module crates whose plugins and hooks the pages use.
rupal_kernel::link_modules!(rupal_module_block, rupal_module_system, rupal_module_user);

async fn send(
    app: &axum::Router,
    method: &str,
    uri: &str,
    cookie: Option<&str>,
    form: Option<&[(&str, &str)]>,
) -> (StatusCode, axum::http::HeaderMap, String) {
    let mut req = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::HOST, "rupal-ref.ddev.site");
    if let Some(c) = cookie {
        req = req.header(header::COOKIE, c);
    }
    let body = match form {
        Some(fields) => {
            req = req.header(header::CONTENT_TYPE, "application/x-www-form-urlencoded");
            let pairs: Vec<String> = fields
                .iter()
                .map(|(k, v)| {
                    format!(
                        "{}={}",
                        rupal_component::php::rawurlencode(k.as_bytes()),
                        rupal_component::php::rawurlencode(v.as_bytes())
                    )
                })
                .collect();
            Body::from(pairs.join("&"))
        }
        None => Body::empty(),
    };
    let r = app.clone().oneshot(req.body(body).unwrap()).await.unwrap();
    let status = r.status();
    let headers = r.headers().clone();
    let bytes = axum::body::to_bytes(r.into_body(), usize::MAX)
        .await
        .unwrap();
    (
        status,
        headers,
        String::from_utf8_lossy(&bytes).into_owned(),
    )
}

/// The `value` of the input named `name` in the HTML.
fn input_value(html: &str, name: &str) -> String {
    let marker = format!("name=\"{name}\" value=\"");
    let start = html.find(&marker).unwrap_or_else(|| panic!("no {name}")) + marker.len();
    let end = html[start..].find('"').unwrap() + start;
    html[start..end].to_owned()
}

async fn session_count(conn: &Connection) -> i64 {
    conn.fetch_field("SELECT COUNT(*) FROM {sessions}", &Args::new())
        .await
        .unwrap()
        .and_then(|v| v.as_i64())
        .unwrap_or(0)
}

#[tokio::test]
async fn login_through_the_form() {
    let Some(url) = rupal_test_support::env("RUPAL_TEST_MYSQL_URL") else {
        return;
    };
    let Some(docroot) = rupal_test_support::reference_docroot() else {
        return;
    };
    let pass = std::env::var("RUPAL_TEST_ADMIN_PASS").unwrap_or_else(|_| "admin".into());
    let conn = Arc::new(
        Connection::connect(&url, ConnectionOptions::default())
            .await
            .unwrap(),
    );
    let site = HttpSite::boot(
        Settings::default(),
        Arc::clone(&conn),
        SiteOptions {
            site_root: Some(docroot),
            session: Some(SessionOptions {
                gc_probability: 0,
                ..SessionOptions::default()
            }),
            ..SiteOptions::default()
        },
    )
    .await
    .unwrap();
    assert!(site.page_error().is_none(), "{:?}", site.page_error());
    let app = Arc::new(site).router();
    let before = session_count(&conn).await;

    // Anonymous pages.
    let (status, _, html) = send(&app, "GET", "/user/login", None, None).await;
    assert_eq!(status, StatusCode::OK, "{html}");
    assert!(html.contains("<title>Log in | "), "{html}");
    let build_id = input_value(&html, "form_build_id");
    assert!(build_id.starts_with("form-"));
    let (status, _, html) = send(&app, "GET", "/user/password", None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(html.contains("id=\"user-pass\""));
    let (status, h, _) = send(&app, "GET", "/user", None, None).await;
    assert_eq!(status, StatusCode::FOUND);
    assert_eq!(h[header::LOCATION], "http://rupal-ref.ddev.site/user/login");
    // The 403 page has the login block with its own form action.
    let (status, _, html) = send(&app, "GET", "/admin", None, None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert!(
        html.contains("action=\"/system/403?destination=/admin\""),
        "{html}"
    );

    // Log in through the form.
    let (status, h, _) = send(
        &app,
        "POST",
        "/user/login",
        None,
        Some(&[
            ("name", "admin"),
            ("pass", &pass),
            ("form_build_id", &build_id),
            ("form_id", "user_login_form"),
            ("op", "Log in"),
        ]),
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    assert_eq!(
        h[header::LOCATION],
        "http://rupal-ref.ddev.site/user/1?check_logged_in=1"
    );
    let cookie = h[header::SET_COOKIE]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned();
    assert_eq!(session_count(&conn).await, before + 1);

    // Logged in.
    let (status, _, html) = send(&app, "GET", "/user/1", Some(&cookie), None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        html.contains("<article class=\"contextual-region profile\">"),
        "{html}"
    );
    assert!(html.contains("user-logged-in"));
    let (status, h, _) = send(&app, "GET", "/user/login", Some(&cookie), None).await;
    assert_eq!(status, StatusCode::FOUND);
    assert_eq!(h[header::LOCATION], "http://rupal-ref.ddev.site/user/1");
    let (status, h, _) = send(&app, "GET", "/user", Some(&cookie), None).await;
    assert_eq!(status, StatusCode::FOUND);
    assert_eq!(h[header::LOCATION], "http://rupal-ref.ddev.site/user/1");
    let (status, h, _) = send(&app, "GET", "/user/logout", Some(&cookie), None).await;
    assert_eq!(status, StatusCode::FOUND);
    assert_eq!(h[header::LOCATION], "/user/logout/confirm");

    // Log out through the confirm form (CSRF token of the session).
    let (status, _, html) = send(&app, "GET", "/user/logout/confirm", Some(&cookie), None).await;
    assert_eq!(status, StatusCode::OK);
    let build_id = input_value(&html, "form_build_id");
    let token = input_value(&html, "form_token");
    // A wrong token keeps the session.
    let (status, _, _) = send(
        &app,
        "POST",
        "/user/logout/confirm",
        Some(&cookie),
        Some(&[
            ("form_build_id", &build_id),
            ("form_token", "wrong"),
            ("form_id", "user_logout_confirm"),
            ("op", "Log out"),
        ]),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(session_count(&conn).await, before + 1);
    let (status, h, _) = send(
        &app,
        "POST",
        "/user/logout/confirm",
        Some(&cookie),
        Some(&[
            ("form_build_id", &build_id),
            ("form_token", &token),
            ("form_id", "user_logout_confirm"),
            ("op", "Log out"),
        ]),
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    assert_eq!(h[header::LOCATION], "http://rupal-ref.ddev.site/");
    assert!(
        h[header::SET_COOKIE]
            .to_str()
            .unwrap()
            .contains("Max-Age=0"),
        "{:?}",
        h[header::SET_COOKIE]
    );
    assert_eq!(session_count(&conn).await, before);
}
