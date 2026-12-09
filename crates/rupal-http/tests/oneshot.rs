//! The HTTP pipeline with axum `oneshot` on a SQLite site: trusted host,
//! 404/405/403/501, OPTIONS, static file rules, session cookie round trip.
//!
//! The expected statuses are those of the PHP reference site (nginx +
//! Drupal 12.0.0-rc1) for the same kind of request (docs/guides/http.md).

// Integration test helpers may unwrap and panic.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use http_body_util::BodyExt;
use rupal_database::{Args, Connection, ConnectionOptions, args};
use rupal_http::{HttpSite, NOT_IMPLEMENTED_HEADER, SiteOptions};
use rupal_kernel::{Clock, Settings};
use rupal_session::{SessionHandler, SessionOptions};
use std::path::Path;
use std::sync::Arc;
use tower::ServiceExt;

const HOST: &str = "example.com";

struct Site {
    app: axum::Router,
    conn: Arc<Connection>,
    _dirs: (tempfile::TempDir, tempfile::TempDir),
}

fn write(root: &Path, rel: &str, text: &str) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

async fn config(conn: &Connection, name: &str, yaml: &str) {
    let value = rupal_yaml::decode(yaml.as_bytes()).unwrap();
    rupal_config::DatabaseStorage::new(conn)
        .write("", name, &value)
        .await
        .unwrap();
}

async fn site(patterns: &[&str]) -> Site {
    let db = tempfile::tempdir().unwrap();
    let url = format!("sqlite://{}", db.path().join("site.sqlite").display());
    let conn = Arc::new(
        Connection::connect(&url, ConnectionOptions::default())
            .await
            .unwrap(),
    );
    rupal_config::DatabaseStorage::new(&conn)
        .ensure_table()
        .await
        .unwrap();
    conn.create_table("sessions", &SessionHandler::schema_definition())
        .await
        .unwrap();
    conn.create_table("key_value", &rupal_keyvalue::schema::key_value())
        .await
        .unwrap();
    for sql in [
        "CREATE TABLE {users_field_data} (uid INT NOT NULL, langcode VARCHAR(12) NOT NULL, preferred_langcode VARCHAR(12), preferred_admin_langcode VARCHAR(12), name VARCHAR(60) NOT NULL, pass VARCHAR(255), mail VARCHAR(254), timezone VARCHAR(32), status SMALLINT, created INT, changed INT, access INT, login INT, init VARCHAR(254), default_langcode SMALLINT NOT NULL)",
        "CREATE TABLE {user__roles} (bundle VARCHAR(128), deleted SMALLINT, entity_id INT, revision_id INT, langcode VARCHAR(32), delta INT, roles_target_id VARCHAR(255))",
        "CREATE TABLE {users} (uid INT NOT NULL, uuid VARCHAR(128), langcode VARCHAR(12))",
        "INSERT INTO {users} (uid, uuid, langcode) VALUES (0, 'a', 'en'), (1, 'b', 'en'), (2, 'c', 'en')",
        "CREATE TABLE {node} (nid INT NOT NULL, type VARCHAR(32), uuid VARCHAR(128), langcode VARCHAR(12))",
        "INSERT INTO {node} (nid, type, uuid, langcode) VALUES (1, 'article', 'n1', 'en'), (2, 'article', 'n2', 'en')",
        "CREATE TABLE {node_field_data} (nid INT NOT NULL, type VARCHAR(32), langcode VARCHAR(12), status SMALLINT, uid INT, title VARCHAR(255), created INT, changed INT, promote SMALLINT, sticky SMALLINT, default_langcode SMALLINT)",
        "INSERT INTO {node_field_data} (nid, type, langcode, status, uid, title, created, changed, promote, sticky, default_langcode) VALUES (1, 'article', 'en', 1, 1, 'Published', 0, 0, 0, 0, 1), (2, 'article', 'en', 0, 1, 'Unpublished', 0, 0, 0, 0, 1)",
        "INSERT INTO {user__roles} (bundle, deleted, entity_id, revision_id, langcode, delta, roles_target_id) VALUES ('user', 0, 2, 2, 'en', 0, 'editor')",
    ] {
        conn.query(sql, &Args::new()).await.unwrap();
    }
    for (uid, name) in [(0, ""), (1, "admin"), (2, "editor")] {
        conn.query(
            "INSERT INTO {users_field_data} (uid, langcode, preferred_langcode, name, mail, timezone, status, default_langcode) VALUES (:uid, 'en', 'en', :name, '', 'UTC', 1, 1)",
            &args![":uid" => uid, ":name" => name],
        )
        .await
        .unwrap();
    }
    config(
        &conn,
        "core.extension",
        "module:\n  node: 0\n  system: 0\n  user: 0\ntheme: {}\nprofile: minimal\n",
    )
    .await;
    config(&conn, "system.site", "page:\n  front: /admin\n").await;
    config(&conn, "user.settings", "register: visitors\n").await;
    config(
        &conn,
        "user.role.anonymous",
        "id: anonymous\nis_admin: false\npermissions:\n  - 'access content'\n",
    )
    .await;
    config(
        &conn,
        "user.role.authenticated",
        "id: authenticated\nis_admin: false\npermissions:\n  - 'access content'\n",
    )
    .await;
    config(
        &conn,
        "user.role.editor",
        "id: editor\nis_admin: false\npermissions:\n  - 'access administration pages'\n",
    )
    .await;
    config(&conn, "node.type.article", "type: article\n").await;

    let docroot = tempfile::tempdir().unwrap();
    let d = docroot.path();
    write(d, "index.php", "<?php\n");
    write(d, "update.php", "<?php\n");
    write(d, "robots.txt", "User-agent: *\n");
    write(d, ".htaccess", "deny\n");
    write(d, "core/misc/drupal.js", "(function(){})();\n");
    write(d, "core/misc/druplicon.png", "png");
    write(d, "core/core.services.yml", "services: {}\n");
    write(d, "core/modules/system/templates/page.html.twig", "x");
    write(d, "core/modules/system/system.module", "<?php\n");
    write(d, "core/modules/system/system.info.yml", "name: System\n");
    write(d, "core/install.php", "<?php\n");
    write(d, "composer.json", "{}\n");
    write(d, "sites/default/files/a.txt", "public file\n");
    write(d, "sites/default/files/evil.php", "<?php\n");
    write(d, "README.md", "readme\n");

    let settings = Settings {
        trusted_host_patterns: patterns.iter().map(|p| (*p).to_owned()).collect(),
        ..Settings::default()
    };
    let http = HttpSite::boot(
        settings,
        Arc::clone(&conn),
        SiteOptions {
            site_root: Some(d.to_path_buf()),
            debug_login: true,
            // A route of the caller (routing files are not read).
            extra_routes: vec![(
                "system".to_owned(),
                "system.csrftest:\n  path: '/csrf-test'\n  defaults:\n    _controller: 'x'\n  requirements:\n    _csrf_token: 'TRUE'\n".to_owned(),
            )],
            clock: Some(Clock::Fixed(1_767_225_600)),
            session: Some(SessionOptions {
                gc_probability: 0,
                ..SessionOptions::default()
            }),
        },
    )
    .await
    .unwrap();
    Site {
        app: Arc::new(http).router(),
        conn,
        _dirs: (db, docroot),
    }
}

struct Got {
    status: StatusCode,
    headers: axum::http::HeaderMap,
    body: String,
}

impl Got {
    fn header(&self, name: impl header::AsHeaderName) -> &str {
        self.headers
            .get(name)
            .map_or("", |v| v.to_str().unwrap_or(""))
    }
}

async fn send(site: &Site, method: &str, uri: &str, host: &str, cookie: Option<&str>) -> Got {
    let mut req = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::HOST, host);
    if let Some(c) = cookie {
        req = req.header(header::COOKIE, c);
    }
    let resp = site
        .app
        .clone()
        .oneshot(req.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = resp.status();
    let headers = resp.headers().clone();
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    Got {
        status,
        headers,
        body: String::from_utf8_lossy(&body).into_owned(),
    }
}

async fn get(site: &Site, uri: &str) -> Got {
    send(site, "GET", uri, HOST, None).await
}

#[tokio::test]
async fn untrusted_or_invalid_host_is_400() {
    let s = site(&[r"^example\.com$"]).await;
    let bad = send(&s, "GET", "/user/login", "evil.com", None).await;
    assert_eq!(bad.status, StatusCode::BAD_REQUEST);
    assert_eq!(bad.header(header::CONTENT_TYPE), "text/plain");
    assert_eq!(
        bad.body,
        "The provided host name is not valid for this server."
    );
    assert_eq!(
        send(&s, "GET", "/user/login", "EXAMPLE.com:8080", None)
            .await
            .status,
        StatusCode::NOT_IMPLEMENTED
    );
    // Static files are served by the web server before Drupal checks the host.
    assert_eq!(
        send(&s, "GET", "/robots.txt", "evil.com", None)
            .await
            .status,
        StatusCode::OK
    );
    let any = site(&[]).await;
    assert_eq!(
        send(&any, "GET", "/user/login", "bad..host", None)
            .await
            .status,
        StatusCode::BAD_REQUEST
    );
}

#[tokio::test]
async fn routing_errors_and_access() {
    let s = site(&[]).await;
    assert_eq!(get(&s, "/no/such/page").await.status, StatusCode::NOT_FOUND);
    // 405 with the methods of all candidate routes, HEAD for GET (PHP: "GET, POST, HEAD").
    let r = send(&s, "DELETE", "/user/login", HOST, None).await;
    assert_eq!(r.status, StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(r.header(header::ALLOW), "GET, POST, HEAD");
    // OptionsRequestSubscriber (PHP: 200, "GET, POST").
    let r = send(&s, "OPTIONS", "/user/login", HOST, None).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.header(header::ALLOW), "GET, POST");
    // Access denied: _permission.
    assert_eq!(get(&s, "/admin").await.status, StatusCode::FORBIDDEN);
    // The front page is /admin (system.site:page.front).
    assert_eq!(get(&s, "/").await.status, StatusCode::FORBIDDEN);
    assert_eq!(get(&s, "/index.php").await.status, StatusCode::FORBIDDEN);
    // Allowed, no controller yet: 501 with the marker.
    let r = get(&s, "/user/login").await;
    assert_eq!(r.status, StatusCode::NOT_IMPLEMENTED);
    assert_eq!(r.header(NOT_IMPLEMENTED_HEADER), "user.login");
    // user.register is a declared static route of user: routed without a docroot.
    let r = get(&s, "/user/register").await;
    assert_eq!(r.status, StatusCode::NOT_IMPLEMENTED);
    assert_eq!(r.header(NOT_IMPLEMENTED_HEADER), "user.register");
    // Parameter conversion: a missing node is 404 before access checks.
    assert_eq!(get(&s, "/node/999").await.status, StatusCode::NOT_FOUND);
    // Node access (NodeAccessControlHandler): a published node is
    // allowed for anonymous users with `access content` (no page site in
    // this test: the controller is not implemented); an unpublished node
    // of another user is denied.
    let r = get(&s, "/node/1").await;
    assert_eq!(r.status, StatusCode::NOT_IMPLEMENTED);
    assert_eq!(
        r.header(rupal_http::NOT_IMPLEMENTED_REASON_HEADER),
        "controller"
    );
    assert_eq!(get(&s, "/node/2").await.status, StatusCode::FORBIDDEN);
    // Config entity parameter: node.type.article exists, nope does not.
    // EntityCreateAccessCheck: anonymous users may not create
    // articles.
    let r = get(&s, "/node/add/article").await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    assert_eq!(
        get(&s, "/node/add/nope").await.status,
        StatusCode::NOT_FOUND
    );
    // RedirectLeadingSlashesSubscriber.
    let r = get(&s, "/user//login?a=1").await;
    assert_eq!(r.status, StatusCode::FOUND);
    assert_eq!(
        r.header(header::LOCATION),
        "http://example.com/user/login?a=1"
    );
    // Symfony RedirectResponse body (htmlspecialchars of the URL).
    assert_eq!(r.header(header::CONTENT_TYPE), "text/html; charset=utf-8");
    assert!(
        r.body
            .contains("<title>Redirecting to http://example.com/user/login?a=1</title>"),
        "{}",
        r.body
    );
    // Absolute URLs keep a non-default port of the Host header.
    let r = send(&s, "GET", "/user//login", "example.com:8088", None).await;
    assert_eq!(
        r.header(header::LOCATION),
        "http://example.com:8088/user/login"
    );
    // User entity access for anonymous: no "access user profiles".
    assert_eq!(get(&s, "/user/1").await.status, StatusCode::FORBIDDEN);
    // _csrf_token without a valid token: 403.
    assert_eq!(get(&s, "/csrf-test").await.status, StatusCode::FORBIDDEN);
    // user AccessDeniedSubscriber: anonymous logout goes to the front page.
    let r = get(&s, "/user/logout").await;
    assert_eq!(r.status, StatusCode::FOUND);
    assert_eq!(r.header(header::LOCATION), "http://example.com/");
    // No session for anonymous requests (lazy start).
    assert!(r.headers.get(header::SET_COOKIE).is_none());
}

/// Every file of a Drupal docroot: the legacy Drupal-theme path.
#[cfg(feature = "drupal-themes")]
#[tokio::test]
async fn static_file_rules_like_nginx() {
    let s = site(&[]).await;
    let r = get(&s, "/core/misc/drupal.js").await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.header(header::CONTENT_TYPE), "text/javascript");
    assert_eq!(r.body, "(function(){})();\n");
    assert_eq!(
        get(&s, "/core/misc/druplicon.png")
            .await
            .header(header::CONTENT_TYPE),
        "image/png"
    );
    assert_eq!(
        get(&s, "/README.md").await.header(header::CONTENT_TYPE),
        "application/octet-stream"
    );
    let r = get(&s, "/sites/default/files/a.txt").await;
    assert_eq!(
        (r.status, r.body.as_str()),
        (StatusCode::OK, "public file\n")
    );
    for denied in [
        "/core/core.services.yml",
        "/core/modules/system/templates/page.html.twig",
        "/core/modules/system/system.module",
        "/composer.json",
        "/.htaccess",
        "/sites/default/files/evil.php",
        "/core/misc/",
        "/sites/default/files/",
    ] {
        assert_eq!(
            get(&s, denied).await.status,
            StatusCode::FORBIDDEN,
            "{denied}"
        );
    }
    let r = get(&s, "/core/misc").await;
    assert_eq!(r.status, StatusCode::MOVED_PERMANENTLY);
    assert_eq!(r.header(header::LOCATION), "/core/misc/");
    // A missing asset goes to Drupal (404 page); a missing script is a server 404.
    let r = get(&s, "/core/misc/missing.js").await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    assert_eq!(r.header(header::CONTENT_TYPE), "text/html; charset=utf-8");
    let r = get(&s, "/nope.php").await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    assert_eq!(r.header(header::CONTENT_TYPE), "text/html");
    // PHP scripts other than index.php and update.php are not ported.
    for script in ["/core/install.php"] {
        let r = get(&s, script).await;
        assert_eq!(r.status, StatusCode::NOT_IMPLEMENTED);
        assert_eq!(r.header(NOT_IMPLEMENTED_HEADER), script);
    }
    // update.php is routed (`system.db_update`): an
    // anonymous user has no `administer software updates`.
    let r = get(&s, "/update.php").await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    assert_eq!(r.header(NOT_IMPLEMENTED_HEADER), "");
    // index.php is the front controller with a path info.
    assert_eq!(
        get(&s, "/index.php/admin").await.status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        send(&s, "POST", "/robots.txt", HOST, None).await.status,
        StatusCode::METHOD_NOT_ALLOWED
    );
    assert_eq!(
        get(&s, "/../etc/passwd").await.status,
        StatusCode::BAD_REQUEST
    );
}

#[tokio::test]
async fn session_cookie_round_trip() {
    let s = site(&[]).await;
    let login = get(&s, "/_rupal/debug/login?name=admin").await;
    assert_eq!(login.status, StatusCode::OK, "{}", login.body);
    let set = login.header(header::SET_COOKIE).to_owned();
    // SESS + sha256(host)[0..32]; HttpOnly, SameSite=Lax (PHP's session cookie).
    assert!(set.starts_with("SESS"), "{set}");
    assert!(
        set.contains("; path=/; domain=.example.com; HttpOnly; SameSite=Lax"),
        "{set}"
    );
    let cookie = set.split(';').next().unwrap().to_owned();
    let rows = s
        .conn
        .fetch_all("SELECT [uid] FROM {sessions}", &Args::new())
        .await
        .unwrap();
    assert_eq!(rows.len(), 1);

    // uid 1 is the super user: /admin passes the access check.
    let r = send(&s, "GET", "/admin", HOST, Some(&cookie)).await;
    assert_eq!(r.status, StatusCode::NOT_IMPLEMENTED);
    assert_eq!(r.header(NOT_IMPLEMENTED_HEADER), "system.admin");
    assert!(r.headers.get(header::SET_COOKIE).is_none());
    // Logged in: user.login is denied, AccessDeniedSubscriber redirects to the profile.
    let r = send(&s, "GET", "/user/login", HOST, Some(&cookie)).await;
    assert_eq!(r.status, StatusCode::FOUND);
    assert_eq!(r.header(header::LOCATION), "http://example.com/user/1");
    // A cookie with an unknown ID is an anonymous session.
    let fake = format!(
        "{}=abcdefghijklmnopqrstuvwxyz0123456789ABCDEFG",
        &cookie[..36]
    );
    assert_eq!(
        send(&s, "GET", "/admin", HOST, Some(&fake)).await.status,
        StatusCode::FORBIDDEN
    );

    // Role permissions: editor has "access administration pages".
    let editor = get(&s, "/_rupal/debug/login?name=editor").await;
    let editor_cookie = editor
        .header(header::SET_COOKIE)
        .split(';')
        .next()
        .unwrap()
        .to_owned();
    let r = send(&s, "GET", "/admin", HOST, Some(&editor_cookie)).await;
    assert_eq!(r.status, StatusCode::NOT_IMPLEMENTED);
    // User entity access: own profile yes, others without "access user
    // profiles" no; uid 1 (super user) sees all; nobody sees uid 0.
    let status = |uri: &'static str, c: String| {
        let s = &s;
        async move { send(s, "GET", uri, HOST, Some(&c)).await.status }
    };
    assert_eq!(
        status("/user/2", editor_cookie.clone()).await,
        StatusCode::NOT_IMPLEMENTED
    );
    assert_eq!(
        status("/user/2/edit", editor_cookie.clone()).await,
        StatusCode::NOT_IMPLEMENTED
    );
    assert_eq!(
        status("/user/1", editor_cookie.clone()).await,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        status("/user/1/cancel", editor_cookie.clone()).await,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        status("/user/2", cookie.clone()).await,
        StatusCode::NOT_IMPLEMENTED
    );
    assert_eq!(
        status("/user/0", cookie.clone()).await,
        StatusCode::FORBIDDEN
    );

    // Logout deletes the row and the cookie.
    let out = send(&s, "GET", "/_rupal/debug/logout", HOST, Some(&cookie)).await;
    assert_eq!(out.status, StatusCode::OK);
    assert!(out.header(header::SET_COOKIE).contains("=; expires="));
    assert_eq!(
        send(&s, "GET", "/admin", HOST, Some(&cookie)).await.status,
        StatusCode::FORBIDDEN
    );
}
