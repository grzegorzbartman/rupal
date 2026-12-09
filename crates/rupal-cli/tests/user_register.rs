//! Visitor self-registration (`user.register`, `RegisterForm` for anonymous
//! users) on a Rupal site (`standard` on
//! SQLite, Rupal's themes), served in process: the three
//! `user.settings:register` modes with `verify_mail` on and off, the form
//! fields, the validation messages, the redirect, the session, the
//! `users_field_data`/`user__roles` rows, the `user` log rows and the mails
//! of the `test_mail_collector` backend.
//!
//! No Drupal file is read. The PHP parity of the same cases is
//! `parity/journeys/user-register` (scratch site).

// Integration test helpers may unwrap and panic.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use axum::body::Body;
use axum::http::{Request, header};
use rupal_database::{Connection, ConnectionOptions, Value as DbValue};
use rupal_php_compat::Value;
use serde_json::Value as Json;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use tower::ServiceExt;

// The modules of the `rupal` binary (crates/rupal-cli/src/main.rs).
rupal_kernel::link_modules!(
    rupal_module_announcements_feed,
    rupal_module_automated_cron,
    rupal_module_basic_auth,
    rupal_module_big_pipe,
    rupal_module_content_moderation,
    rupal_module_contextual,
    rupal_module_block,
    rupal_module_block_content,
    rupal_module_comment,
    rupal_module_config_translation,
    rupal_module_content_translation,
    rupal_module_ckeditor5,
    rupal_module_editor,
    rupal_module_dblog,
    rupal_module_field_ui,
    rupal_module_link,
    rupal_module_locale,
    rupal_module_menu_link_content,
    rupal_module_menu_ui,
    rupal_module_migrate,
    rupal_module_navigation,
    rupal_module_file,
    rupal_module_filter,
    rupal_module_help,
    rupal_module_image,
    rupal_module_jsonapi,
    rupal_module_language,
    rupal_module_layout_builder,
    rupal_module_layout_discovery,
    rupal_module_media,
    rupal_module_media_library,
    rupal_module_node,
    rupal_module_responsive_image,
    rupal_module_rest,
    rupal_module_rupal_migrate_test,
    rupal_module_rupal_parity,
    rupal_module_standard,
    rupal_module_system,
    rupal_module_taxonomy,
    rupal_module_update,
    rupal_module_user,
    rupal_module_views,
    rupal_module_views_ui,
    rupal_module_workflows,
    rupal_module_workspaces,
    rupal_module_workspaces_ui
);

/// Installs `standard`; each test has its own folder.
fn install(tag: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("rupal-user-register-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for d in ["files", "private", "tmp"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    std::fs::write(
        dir.join("settings.toml"),
        format!(
            "hash_salt = \"rupal-user-register-salt-0123456789abcdef\"\n\
             file_public_path = \"{d}/files\"\n\
             file_public_base_url = \"/files\"\n\
             file_private_path = \"{d}/private\"\n\
             file_temp_path = \"{d}/tmp\"\n\n\
             [databases.default.default]\n\
             driver = \"sqlite\"\n\
             database = \"{d}/db.sqlite\"\n",
            d = dir.display()
        ),
    )
    .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_rupal"))
        .args(["--settings", "settings.toml", "site:install", "standard"])
        .args(["--account-pass", "admin", "--site-name", "Rupal"])
        .args(["--site-mail", "site@example.com"])
        .current_dir(&dir)
        .env_remove("RUPAL_DATABASE_URL")
        .env_remove("RUPAL_HASH_SALT")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "site:install standard: {}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    dir
}

async fn boot(dir: &Path) -> (axum::Router, Arc<Connection>) {
    let settings = rupal_cli::load_settings(Some(&dir.join("settings.toml"))).unwrap();
    let conn = Arc::new(
        Connection::connect(
            &format!("sqlite://{}", dir.join("db.sqlite").display()),
            ConnectionOptions::default(),
        )
        .await
        .unwrap(),
    );
    let site = rupal_http::HttpSite::boot(
        settings,
        Arc::clone(&conn),
        rupal_http::SiteOptions {
            site_root: Some(dir.to_path_buf()),
            debug_login: true,
            ..Default::default()
        },
    )
    .await
    .unwrap();
    (Arc::new(site).router(), conn)
}

struct Response {
    status: u16,
    cookies: Vec<String>,
    location: String,
    body: String,
}

async fn request(
    app: &axum::Router,
    method: &str,
    uri: &str,
    cookie: &str,
    form: Option<&[(&str, String)]>,
) -> Response {
    let mut req = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::HOST, "127.0.0.1");
    if !cookie.is_empty() {
        req = req.header(header::COOKIE, cookie);
    }
    let body = match form {
        Some(fields) => {
            req = req.header(header::CONTENT_TYPE, "application/x-www-form-urlencoded");
            let encoded: Vec<String> = fields
                .iter()
                .map(|(k, v)| format!("{}={}", urlencode(k), urlencode(v)))
                .collect();
            Body::from(encoded.join("&"))
        }
        None => Body::empty(),
    };
    let r = app.clone().oneshot(req.body(body).unwrap()).await.unwrap();
    let status = r.status().as_u16();
    let cookies = r
        .headers()
        .get_all(header::SET_COOKIE)
        .iter()
        .map(|v| v.to_str().unwrap().split(';').next().unwrap().to_owned())
        .collect();
    let location = r
        .headers()
        .get(header::LOCATION)
        .map(|v| v.to_str().unwrap().to_owned())
        .unwrap_or_default();
    let body = axum::body::to_bytes(r.into_body(), usize::MAX)
        .await
        .unwrap();
    Response {
        status,
        cookies,
        location,
        body: String::from_utf8_lossy(&body).into_owned(),
    }
}

fn urlencode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn input_value(html: &str, name: &str) -> Option<String> {
    let re = regex::Regex::new(r"<input[^>]*>").unwrap();
    let attr = |tag: &str, a: &str| {
        regex::Regex::new(&format!(r#"\s{a}="([^"]*)""#))
            .unwrap()
            .captures(tag)
            .map(|c| c[1].to_owned())
    };
    re.find_iter(html)
        .map(|m| m.as_str())
        .find(|tag| attr(tag, "name").as_deref() == Some(name))
        .map(|tag| attr(tag, "value").unwrap_or_default().replace("&amp;", "&"))
}

/// The hidden fields of the register form (no `form_token` for anonymous
/// users) and the given values.
fn form_fields(page: &str, values: &[(&str, &str)]) -> Vec<(&'static str, String)> {
    let mut out: Vec<(&'static str, String)> = Vec::new();
    for n in ["form_build_id", "form_token", "form_id"] {
        if let Some(v) = input_value(page, n) {
            out.push((n, v));
        }
    }
    for (k, v) in values {
        out.push((Box::leak(k.to_string().into_boxed_str()), (*v).to_owned()));
    }
    out
}

fn path(location: &str) -> String {
    location
        .split_once("://")
        .and_then(|(_, rest)| rest.find('/').map(|i| rest[i..].to_owned()))
        .unwrap_or_else(|| location.to_owned())
}

/// Sets `user.settings:register` and `verify_mail`, `system.mail` to the
/// test mail collector, and empties the collected mails.
async fn configure(conn: &Arc<Connection>, register: &str, verify_mail: bool) {
    let storage = rupal_config::DatabaseStorage::cached(conn);
    let Some(Value::Array(mut user)) = storage.read("", "user.settings").await.unwrap() else {
        panic!("no user.settings");
    };
    user.insert("register", Value::str(register));
    user.insert("verify_mail", Value::Bool(verify_mail));
    storage
        .write("", "user.settings", &Value::Array(user))
        .await
        .unwrap();
    let Some(Value::Array(mut mail)) = storage.read("", "system.mail").await.unwrap() else {
        panic!("no system.mail");
    };
    let mut interface = rupal_php_compat::PhpArray::new();
    interface.insert("default", Value::str("test_mail_collector"));
    mail.insert("interface", Value::Array(interface));
    storage
        .write("", "system.mail", &Value::Array(mail))
        .await
        .unwrap();
    set_timezone(conn, "UTC").await;
    // Config::save(): the cache tags of the objects (the page cache keeps
    // the anonymous 403 page of `user.register`, tagged
    // `config:user.settings`).
    rupal_cache::invalidate_tags_now(
        conn,
        &["config:user.settings".into(), "config:system.mail".into()],
    )
    .await
    .unwrap();
    state(conn)
        .delete(rupal_mail::TEST_MAIL_COLLECTOR_STATE)
        .await
        .unwrap();
}

/// Sets `system.date:timezone.default` (the site installer writes
/// `Etc/UTC`, a zone that `User::getAllowedTimezones()` does not allow).
async fn set_timezone(conn: &Arc<Connection>, zone: &str) {
    let storage = rupal_config::DatabaseStorage::cached(conn);
    let Some(Value::Array(mut date)) = storage.read("", "system.date").await.unwrap() else {
        panic!("no system.date");
    };
    let Some(Value::Array(mut tz)) = date.get("timezone").cloned() else {
        panic!("no system.date:timezone");
    };
    tz.insert("default", Value::str(zone));
    date.insert("timezone", Value::Array(tz));
    storage
        .write("", "system.date", &Value::Array(date))
        .await
        .unwrap();
    rupal_cache::invalidate_tags_now(conn, &["config:system.date".into()])
        .await
        .unwrap();
}

fn state(conn: &Arc<Connection>) -> rupal_keyvalue::State {
    rupal_keyvalue::State::new(Arc::new(rupal_keyvalue::DatabaseStorage::new(
        Arc::clone(conn),
        "state",
    )))
}

async fn mails(conn: &Arc<Connection>) -> Vec<Json> {
    match state(conn)
        .get(rupal_mail::TEST_MAIL_COLLECTOR_STATE)
        .await
        .unwrap()
    {
        Some(Json::Array(a)) => a,
        _ => Vec::new(),
    }
}

/// The `users_field_data` row of `name` (column → PHP string).
async fn user_row(
    conn: &Connection,
    name: &str,
) -> Option<std::collections::BTreeMap<String, String>> {
    let rows = conn
        .fetch_all(
            "SELECT * FROM {users_field_data} WHERE [name] = :name",
            &rupal_database::args![":name" => name.to_owned()],
        )
        .await
        .unwrap();
    rows.first().map(|r| {
        r.columns()
            .iter()
            .map(|(k, v)| {
                (
                    k.clone(),
                    match v {
                        DbValue::Null => "NULL".to_owned(),
                        other => other.to_php_string().unwrap_or_default(),
                    },
                )
            })
            .collect()
    })
}

async fn count(conn: &Connection, sql: &str) -> i64 {
    conn.fetch_field(sql, &rupal_database::Args::default())
        .await
        .unwrap()
        .and_then(|v| v.as_i64())
        .unwrap_or(-1)
}

/// The `user` log rows after `wid` (message, variables, uid).
async fn user_log(conn: &Connection, after: i64) -> Vec<(String, String, i64)> {
    conn.fetch_all(
        "SELECT [message], [variables], [uid] FROM {watchdog} WHERE [type] = 'user' AND [wid] > :wid ORDER BY [wid]",
        &rupal_database::args![":wid" => after],
    )
    .await
    .unwrap()
    .iter()
    .map(|r| {
        let s = |c: &str| r.get(c).and_then(DbValue::to_php_string).unwrap_or_default();
        (s("message"), s("variables"), r.get("uid").and_then(DbValue::as_i64).unwrap_or(-1))
    })
    .collect()
}

async fn max_wid(conn: &Connection) -> i64 {
    count(conn, "SELECT COALESCE(MAX(wid), 0) FROM watchdog").await
}

/// Posts the register form with `values`; returns the response and the
/// session cookie of the form page.
async fn register(app: &axum::Router, values: &[(&str, &str)]) -> (Response, String) {
    let page = request(app, "GET", "/user/register", "", None).await;
    assert_eq!(page.status, 200, "{}", page.body);
    let cookie = page.cookies.first().cloned().unwrap_or_default();
    let mut fields = form_fields(&page.body, values);
    fields.push(("op", "Create new account".to_owned()));
    let r = request(app, "POST", "/user/register", &cookie, Some(&fields)).await;
    (r, cookie)
}

fn mail_field<'a>(m: &'a Json, k: &str) -> &'a str {
    m[k].as_str().unwrap_or_default()
}

#[tokio::test]
async fn visitor_registration_follows_the_register_setting() {
    let dir = install("modes");
    let (app, conn) = boot(&dir).await;

    // admin_only: access denied for visitors, like PHP's RegisterAccessCheck.
    configure(&conn, "admin_only", true).await;
    assert_eq!(
        request(&app, "GET", "/user/register", "", None)
            .await
            .status,
        403
    );

    // visitors, verify_mail off: password fields, an active account, the
    // welcome mail, logged in, redirected to the front page.
    configure(&conn, "visitors", false).await;
    let form = request(&app, "GET", "/user/register", "", None).await;
    assert_eq!(form.status, 200, "{}", form.body);
    assert!(form.body.contains("name=\"pass[pass1]\""), "{}", form.body);
    assert!(form.body.contains("name=\"mail\""));
    assert!(form.body.contains("name=\"name\""));
    assert!(!form.body.contains("name=\"status\""));
    assert!(!form.body.contains("name=\"notify\""));
    assert!(!form.body.contains("name=\"roles["));
    assert!(form.body.contains("Create new account"));
    let wid = max_wid(&conn).await;
    let (r, _) = register(
        &app,
        &[
            ("mail", "reg-a@example.com"),
            ("name", "reg-a"),
            ("pass[pass1]", "reg-pass-1"),
            ("pass[pass2]", "reg-pass-1"),
        ],
    )
    .await;
    assert_eq!(r.status, 303, "{}", r.body);
    assert_eq!(path(&r.location), "/?check_logged_in=1");
    let row = user_row(&conn, "reg-a").await.expect("reg-a saved");
    assert_eq!(row["uid"], "2");
    assert_eq!(row["mail"], "reg-a@example.com");
    assert_eq!(row["init"], "reg-a@example.com");
    assert_eq!(row["status"], "1");
    assert_eq!(row["langcode"], "en");
    assert_eq!(row["preferred_langcode"], "en");
    assert_eq!(row["preferred_admin_langcode"], "en");
    assert_eq!(row["default_langcode"], "1");
    assert_ne!(row["login"], "0");
    assert_ne!(row["access"], "0");
    assert!(rupal_password::password_verify(b"reg-pass-1", &row["pass"]));
    assert_eq!(
        count(
            &conn,
            "SELECT COUNT(*) FROM user__roles WHERE entity_id = 2"
        )
        .await,
        0
    );
    let log = user_log(&conn, wid).await;
    assert_eq!(log.len(), 2, "{log:?}");
    assert_eq!(log[0].0, "New user: %name %email.");
    assert!(log[0].1.contains("reg-a@example.com"), "{}", log[0].1);
    assert_eq!(log[0].2, 0);
    assert_eq!(log[1].0, "Session opened for %name.");
    assert_eq!(log[1].2, 2);
    let sent = mails(&conn).await;
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert_eq!(
        mail_field(&sent[0], "id"),
        "user_register_no_approval_required"
    );
    assert_eq!(mail_field(&sent[0], "to"), "reg-a@example.com");
    assert_eq!(mail_field(&sent[0], "from"), "site@example.com");
    assert_eq!(
        mail_field(&sent[0], "subject"),
        "Account details for reg-a at Rupal"
    );
    let body = mail_field(&sent[0], "body");
    assert!(
        body.contains("Thank you for registering at Rupal."),
        "{body}"
    );
    assert!(body.contains("/user/reset/2/"), "{body}");
    // The session is the new user's: the front page shows the message.
    let session = r.cookies.first().cloned().expect("a session cookie");
    let front = request(&app, "GET", "/", &session, None).await;
    assert!(
        front
            .body
            .contains("Registration successful. You are now logged in."),
        "{}",
        front.body
    );
    assert!(front.body.contains("/user/logout"), "logged in");
    // A logged-in user may not register again: AccessDeniedSubscriber sends
    // them to their user page.
    let again = request(&app, "GET", "/user/register", &session, None).await;
    assert_eq!(again.status, 302);
    assert_eq!(path(&again.location), "/user/2/edit");

    // visitors, verify_mail on: no password fields, an active account with
    // a generated password, the welcome mail with the one-time link, not
    // logged in.
    configure(&conn, "visitors", true).await;
    let form = request(&app, "GET", "/user/register", "", None).await;
    assert!(!form.body.contains("name=\"pass[pass1]\""), "{}", form.body);
    let wid = max_wid(&conn).await;
    let (r, cookie) = register(&app, &[("mail", "reg-b@example.com"), ("name", "reg-b")]).await;
    assert_eq!(r.status, 303, "{}", r.body);
    assert_eq!(path(&r.location), "/");
    let row = user_row(&conn, "reg-b").await.expect("reg-b saved");
    assert_eq!(row["status"], "1");
    assert_eq!(row["login"], "0");
    assert_eq!(row["access"], "0");
    assert!(
        row["pass"].starts_with("$argon2id$") || row["pass"].starts_with("$2y$"),
        "{}",
        row["pass"]
    );
    let log = user_log(&conn, wid).await;
    assert_eq!(
        log.iter().map(|l| l.0.as_str()).collect::<Vec<_>>(),
        ["New user: %name %email."]
    );
    let sent = mails(&conn).await;
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert_eq!(mail_field(&sent[0], "key"), "register_no_approval_required");
    assert_eq!(mail_field(&sent[0], "to"), "reg-b@example.com");
    assert!(mail_field(&sent[0], "body").contains("/user/reset/3/"));
    let session = r.cookies.first().cloned().unwrap_or(cookie);
    let front = request(&app, "GET", "/", &session, None).await;
    assert!(
        front.body.contains(
            "A welcome message with further instructions has been sent to your email address."
        ),
        "{}",
        front.body
    );
    assert!(!front.body.contains("/user/logout"), "not logged in");

    // visitors_admin_approval, verify_mail on: a blocked account, the
    // pending mails to the user and to the site mail.
    configure(&conn, "visitors_admin_approval", true).await;
    let wid = max_wid(&conn).await;
    let (r, cookie) = register(&app, &[("mail", "reg-c@example.com"), ("name", "reg-c")]).await;
    assert_eq!(r.status, 303, "{}", r.body);
    assert_eq!(path(&r.location), "/");
    let row = user_row(&conn, "reg-c").await.expect("reg-c saved");
    assert_eq!(row["status"], "0");
    assert_eq!(row["login"], "0");
    assert_eq!(user_log(&conn, wid).await.len(), 1);
    let sent = mails(&conn).await;
    assert_eq!(sent.len(), 2, "{sent:?}");
    assert_eq!(mail_field(&sent[0], "key"), "register_pending_approval");
    assert_eq!(mail_field(&sent[0], "to"), "reg-c@example.com");
    assert_eq!(
        mail_field(&sent[0], "subject"),
        "Account details for reg-c at Rupal (pending admin approval)"
    );
    assert_eq!(
        mail_field(&sent[1], "key"),
        "register_pending_approval_admin"
    );
    assert_eq!(mail_field(&sent[1], "to"), "site@example.com");
    assert!(sent[1]["reply-to"].is_null());
    assert!(mail_field(&sent[1], "body").contains("reg-c has applied for an account."));
    let session = r.cookies.first().cloned().unwrap_or(cookie);
    let front = request(&app, "GET", "/", &session, None).await;
    assert!(
        front
            .body
            .contains("Thank you for applying for an account. Your account is currently pending approval by the site administrator.<br />In the meantime, a welcome message with further instructions has been sent to your email address."),
        "{}",
        front.body
    );

    // visitors_admin_approval, verify_mail off: the chosen password, blocked.
    configure(&conn, "visitors_admin_approval", false).await;
    let (r, _) = register(
        &app,
        &[
            ("mail", "reg-d@example.com"),
            ("name", "reg-d"),
            ("pass[pass1]", "reg-pass-4"),
            ("pass[pass2]", "reg-pass-4"),
        ],
    )
    .await;
    assert_eq!(r.status, 303, "{}", r.body);
    let row = user_row(&conn, "reg-d").await.expect("reg-d saved");
    assert_eq!(row["status"], "0");
    assert!(rupal_password::password_verify(b"reg-pass-4", &row["pass"]));
    assert_eq!(mails(&conn).await.len(), 2);

    // An administrator creates an account with "Notify user of new
    // account": the `register_admin_created` mail and PHP's message.
    configure(&conn, "admin_only", true).await;
    let admin = request(&app, "GET", "/_rupal/debug/login?name=admin", "", None).await;
    assert_eq!(admin.status, 200, "{}", admin.body);
    let admin = admin.cookies.first().unwrap().clone();
    let page = request(&app, "GET", "/admin/people/create", &admin, None).await;
    assert_eq!(page.status, 200, "{}", page.body);
    let mut fields = form_fields(
        &page.body,
        &[
            ("mail", "reg-e@example.com"),
            ("name", "reg-e"),
            ("pass[pass1]", "reg-pass-5"),
            ("pass[pass2]", "reg-pass-5"),
            ("status", "1"),
            ("notify", "1"),
        ],
    );
    fields.push(("op", "Create new account".to_owned()));
    let r = request(&app, "POST", "/admin/people/create", &admin, Some(&fields)).await;
    assert_eq!(r.status, 303, "{}", r.body);
    let sent = mails(&conn).await;
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert_eq!(mail_field(&sent[0], "key"), "register_admin_created");
    assert_eq!(mail_field(&sent[0], "to"), "reg-e@example.com");
    let next = request(&app, "GET", &path(&r.location), &admin, None).await;
    assert!(
        next.body.contains(
            "A welcome message with further instructions has been emailed to the new user <a href=\"/user/6\"><em class=\"placeholder\">reg-e</em></a>."
        ),
        "{}",
        next.body
    );

    std::fs::remove_dir_all(&dir).unwrap();
}

#[tokio::test]
async fn visitor_registration_validates_like_php() {
    let dir = install("validate");
    let (app, conn) = boot(&dir).await;
    configure(&conn, "visitors", false).await;
    let users = count(&conn, "SELECT COUNT(*) FROM users").await;
    for (values, messages) in [
        (
            [
                ("mail", "ADMIN@example.com"),
                ("name", "Admin"),
                ("pass[pass1]", "x1"),
                ("pass[pass2]", "x1"),
            ],
            vec![
                "The username <em class=\"placeholder\">Admin</em> is already taken.",
                "The email address <em class=\"placeholder\">ADMIN@example.com</em> is already taken.",
            ],
        ),
        (
            [
                ("mail", "not-a-mail"),
                ("name", "bad<name>"),
                ("pass[pass1]", "x1"),
                ("pass[pass2]", "x2"),
            ],
            vec![
                "The email address <em class=\"placeholder\">not-a-mail</em> is not valid. Use the format user@example.com.",
                "The username contains an invalid character.",
                "The specified passwords do not match.",
            ],
        ),
    ] {
        let (r, _) = register(&app, &values).await;
        assert_eq!(r.status, 200, "{}", r.body);
        for m in messages {
            assert!(r.body.contains(m), "{m}: {}", r.body);
        }
    }
    // The installer's `Etc/UTC` is the value of the hidden time zone; the
    // entity constraint refuses it, as on PHP (the parity journey's
    // `etc_utc` case).
    set_timezone(&conn, "Etc/UTC").await;
    let (r, _) = register(
        &app,
        &[
            ("mail", "reg-z@example.com"),
            ("name", "reg-z"),
            ("pass[pass1]", "x1"),
            ("pass[pass2]", "x1"),
        ],
    )
    .await;
    assert_eq!(r.status, 200, "{}", r.body);
    assert!(
        r.body
            .contains("The value you selected is not a valid choice."),
        "{}",
        r.body
    );
    assert_eq!(count(&conn, "SELECT COUNT(*) FROM users").await, users);
    assert!(mails(&conn).await.is_empty());
    std::fs::remove_dir_all(&dir).unwrap();
}
