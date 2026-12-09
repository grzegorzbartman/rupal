//! `user_login_form` and `user_pass` against PHP (`tests/fixtures/forms.json`):
//! the processed forms (anonymous; user_login_form also as user 1 with the
//! CSRF token element) and programmatic submissions (`FormBuilder::submitForm`)
//! with empty and wrong input, unknown users and good credentials: errors,
//! storage, values, messages and flood events. Then a real login (session
//! regenerated, `uid` in the session, redirect to the user page).
//!
//! SQLite always runs; MySQL runs with `RUPAL_TEST_MYSQL_URL` (tables with the
//! prefix `rupal_test_form_`, dropped at the end).

#![allow(clippy::unwrap_used, clippy::panic, clippy::expect_used)]

mod common;

use rupal_database::{Args, Connection, ConnectionOptions, Value as DbValue, args};
use rupal_form::user::{LoginSession, UserLoginForm, UserPasswordForm};
use rupal_form::{
    BuildResult, FormBuilder, FormContext, FormInterface, FormRequest, FormState, MemoryMessenger,
    Messenger,
};
use rupal_kernel::{ManualTime, TimeInterface};
use rupal_keyvalue::DatabaseFlood;
use rupal_password::{PasswordInterface, PhpPassword};
use rupal_php_compat::{PhpArray, Value};
use rupal_render::php_json::array_to_json;
use rupal_session::{
    FloodConfig, RequestInfo, SessionConfiguration, SessionHandler, SessionManager, SessionOptions,
    UserAuthentication,
};
use serde_json::{Value as Json, json};
use std::sync::Arc;

const PREFIX: &str = "rupal_test_form_";
const T0: i64 = 1_767_225_600;

async fn connect(url: &str) -> Arc<Connection> {
    Arc::new(
        Connection::connect(
            url,
            ConnectionOptions {
                prefix: PREFIX.into(),
                ..ConnectionOptions::default()
            },
        )
        .await
        .unwrap(),
    )
}

fn sqlite_url(tag: &str) -> String {
    let dir = std::env::temp_dir().join(format!("rupal-form-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("t.sqlite");
    let _ = std::fs::remove_file(&file);
    format!("sqlite://{}", file.display())
}

/// `users_field_data` with user 1 `admin`/`admin` (argon2id, like the reference site).
async fn make_users(conn: &Connection) {
    for t in ["users_field_data", "user__roles", "flood", "sessions"] {
        conn.drop_table(t).await.unwrap();
    }
    conn.query(
        "CREATE TABLE {users_field_data} (uid INT NOT NULL, langcode VARCHAR(12) NOT NULL, preferred_langcode VARCHAR(12), preferred_admin_langcode VARCHAR(12), name VARCHAR(60) NOT NULL, pass VARCHAR(255), mail VARCHAR(254), timezone VARCHAR(32), status SMALLINT, created INT, changed INT, access INT, login INT, init VARCHAR(254), default_langcode SMALLINT NOT NULL)",
        &Args::new(),
    )
    .await
    .unwrap();
    conn.query(
        "CREATE TABLE {user__roles} (bundle VARCHAR(128), deleted SMALLINT, entity_id INT, revision_id INT, langcode VARCHAR(32), delta INT, roles_target_id VARCHAR(255))",
        &Args::new(),
    )
    .await
    .unwrap();
    let hash = PhpPassword::default().hash(b"admin").unwrap();
    for (uid, name, pass, mail) in [
        (0, "", None, ""),
        (1, "admin", Some(hash.as_str()), "admin@example.com"),
    ] {
        conn.query(
            "INSERT INTO {users_field_data} (uid, langcode, preferred_langcode, name, pass, mail, timezone, status, default_langcode) VALUES (:uid, 'en', 'en', :name, :pass, :mail, 'UTC', 1, 1)",
            &args![":uid" => uid, ":name" => name, ":pass" => pass.map_or(DbValue::Null, DbValue::from), ":mail" => mail],
        )
        .await
        .unwrap();
    }
}

struct Site {
    conn: Arc<Connection>,
    time: Arc<ManualTime>,
}

impl Site {
    fn flood(&self) -> DatabaseFlood {
        let t: Arc<dyn TimeInterface> = self.time.clone();
        DatabaseFlood::new(self.conn.clone(), t)
    }

    fn auth(&self) -> UserAuthentication {
        let p: Arc<dyn PasswordInterface> = Arc::new(PhpPassword::default());
        UserAuthentication::new(self.conn.clone(), p)
    }

    fn login_form(&self, session: Option<LoginSession>) -> UserLoginForm {
        UserLoginForm {
            auth: self.auth(),
            flood: self.flood(),
            flood_config: FloodConfig::default(),
            session,
            logger: None,
        }
    }

    fn pass_form(&self) -> UserPasswordForm {
        UserPasswordForm {
            conn: self.conn.clone(),
            auth: self.auth(),
            flood: self.flood(),
            flood_config: FloodConfig::default(),
            current_user_mail: None,
            mailer: None,
        }
    }

    async fn flood_rows(&self) -> Json {
        if !self.conn.table_exists("flood").await.unwrap() {
            return json!([]);
        }
        let rows = self
            .conn
            .fetch_all(
                "SELECT [event], [identifier] FROM {flood} ORDER BY [fid]",
                &Args::new(),
            )
            .await
            .unwrap();
        Json::Array(
            rows.iter()
                .map(|r| json!({"event": r.get_str("event").unwrap_or_default(), "identifier": r.get_str("identifier").unwrap_or_default()}))
                .collect(),
        )
    }
}

fn context(path: &str, uid: u64) -> FormContext {
    let mut ctx = FormContext::new(FormRequest {
        request_uri: path.into(),
        ..FormRequest::default()
    });
    let mut info = (*ctx.element_info).clone();
    rupal_form::element_info::default_admin_alter(&mut info);
    ctx.element_info = Arc::new(info);
    ctx.uid = uid;
    ctx
}

fn case<'a>(fixture: &'a Json, name: &str) -> &'a Json {
    fixture["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == name)
        .unwrap()
}

async fn display_cases(site: &Site) -> Vec<String> {
    let fixture = common::load("forms.json");
    let mut failures = Vec::new();
    for (name, uid) in [
        ("user_login_form_anonymous", 0),
        ("user_pass_anonymous", 0),
        ("user_login_form_admin", 1),
    ] {
        let c = case(&fixture, name);
        let mut ctx = context(c["path"].as_str().unwrap(), uid);
        if uid > 0 {
            let store = Arc::new(rupal_keyvalue::MemoryStorage::new(
                rupal_keyvalue::State::COLLECTION,
            ));
            let pk = Arc::new(rupal_keyvalue::PrivateKey::new(Arc::new(
                rupal_keyvalue::State::new(store),
            )));
            let m = SessionManager::new(
                SessionHandler::new(site.conn.clone(), site.time.clone()),
                SessionConfiguration::new(SessionOptions::default()),
                site.time.clone(),
                None,
            );
            let session = m.start(&request_info(), |_| None).await.unwrap();
            ctx.csrf = Some(rupal_form::Csrf {
                generator: Arc::new(rupal_keyvalue::CsrfTokenGenerator::new(pk, "salt")),
                session,
            });
        }
        let form_obj: Box<dyn FormInterface> = if name.starts_with("user_pass") {
            Box::new(site.pass_form())
        } else {
            Box::new(site.login_form(None))
        };
        let mut builder = FormBuilder::new(ctx);
        let BuildResult::Form(form) = builder
            .get_form(form_obj.as_ref(), Vec::new())
            .await
            .unwrap()
        else {
            panic!("{name}: response");
        };
        let php = common::canon(&c["form"]);
        let rust = common::canon(&array_to_json(&form));
        if let Some(d) = common::first_diff(&php, &rust) {
            failures.push(format!("{name}: {d}"));
        }
    }
    failures
}

fn request_info() -> RequestInfo {
    RequestInfo {
        host: "rupal-ref.ddev.site".into(),
        base_path: String::new(),
        secure: false,
    }
}

async fn submit_cases(site: &Site) -> (usize, Vec<String>) {
    let fixture = common::load("forms.json");
    let mut failures = Vec::new();
    let mut n = 0;
    for c in fixture["cases"].as_array().unwrap() {
        if c["submit"] != json!(true) {
            continue;
        }
        n += 1;
        let name = c["name"].as_str().unwrap();
        site.conn.drop_table("flood").await.unwrap();
        let messenger = Arc::new(MemoryMessenger::default());
        let mut ctx = context("/user/login", 0);
        ctx.messenger = messenger.clone();
        let mut state = FormState::new();
        state.values = common::array(&c["values_in"]);
        let mut builder = FormBuilder::new(ctx);
        let form_obj: Box<dyn FormInterface> = if name.starts_with("pass_") {
            Box::new(site.pass_form())
        } else {
            Box::new(site.login_form(None))
        };
        builder
            .submit_form(form_obj.as_ref(), &mut state)
            .await
            .unwrap();
        let mut diffs = Vec::new();
        let php_state = &c["state"];
        let mut storage = state.storage.clone();
        // The PHP recorder subclass of the fixture marks its submit call.
        if c["name"].as_str().unwrap().starts_with("login_") && state.executed {
            storage.insert("rupal_submit_called", Value::Bool(true));
        }
        let rust = json!({
            "errors": array_to_json(&state.errors_array()),
            "storage": array_to_json(&storage),
            "values": array_to_json(&state.values),
            "executed": state.executed,
            "submitted": state.submitted,
        });
        for key in ["errors", "storage", "values", "executed", "submitted"] {
            let a = common::canon(&php_state[key]);
            let b = common::canon(&rust[key]);
            if a != b {
                diffs.push(format!(
                    "{key}: {}",
                    common::first_diff(&a, &b).unwrap_or_default()
                ));
            }
        }
        // PHP's redirect of the login recorder is not set (submit recorded only).
        if name.starts_with("pass_") && state.executed {
            let r = state.redirect.as_ref().map(|u| format!("{:?}", u.target));
            if !r.unwrap_or_default().contains("<front>") {
                diffs.push("redirect: expected <front>".into());
            }
        }
        let mut m = serde_json::Map::new();
        for (k, list) in messenger.delete_all() {
            m.insert(
                k,
                Json::Array(
                    list.iter()
                        .map(rupal_render::php_json::value_to_json)
                        .collect(),
                ),
            );
        }
        if common::canon(&Json::Object(m.clone())) != common::canon(&c["messages"]) {
            diffs.push(format!(
                "messages php {} rust {}",
                c["messages"],
                Json::Object(m)
            ));
        }
        let flood = site.flood_rows().await;
        if flood != c["flood"] {
            diffs.push(format!("flood php {} rust {flood}", c["flood"]));
        }
        if !diffs.is_empty() {
            failures.push(format!("{name}:\n  {}", diffs.join("\n  ")));
        }
    }
    (n, failures)
}

/// A real login: the session is regenerated, holds the uid, and the form
/// redirects to the user page.
async fn login_session(site: &Site) {
    site.conn.drop_table("flood").await.unwrap();
    let manager = Arc::new(SessionManager::new(
        SessionHandler::new(site.conn.clone(), site.time.clone()),
        SessionConfiguration::new(SessionOptions {
            gc_probability: 0,
            ..SessionOptions::default()
        }),
        site.time.clone(),
        None,
    ));
    let session = manager.start(&request_info(), |_| None).await.unwrap();
    let form = site.login_form(Some(LoginSession {
        manager: manager.clone(),
        session: session.clone(),
    }));
    let mut ctx = context("/user/login", 0);
    ctx.url = Some(Arc::new(|u: &rupal_routing::Url| match &u.target {
        rupal_routing::UrlTarget::Route { name, parameters }
            if name.as_str() == "entity.user.canonical" =>
        {
            Some(format!(
                "http://rupal-ref.ddev.site/user/{}",
                rupal_form::php::str_of(parameters, "user")
            ))
        }
        _ => None,
    }));
    // A browser POST (not programmatic): the redirect becomes a 303 response.
    let mut post = PhpArray::new();
    post.insert("name", Value::str("admin"));
    post.insert("pass", Value::str("admin"));
    post.insert("form_id", Value::str("user_login_form"));
    post.insert("form_build_id", Value::str("form-x"));
    post.insert("op", Value::str("Log in"));
    ctx.request.method = "POST".into();
    ctx.request.post = post;
    let mut builder = FormBuilder::new(ctx);
    let mut state = FormState::new();
    let r = builder.build_form(&form, &mut state).await.unwrap();
    let BuildResult::Response(resp) = r else {
        panic!("no redirect: {:?}", state.errors)
    };
    assert_eq!(resp.status, 303);
    assert_eq!(
        resp.location.as_deref(),
        Some("http://rupal-ref.ddev.site/user/1")
    );
    assert_eq!(session.uid(), 1);
    let cookie = manager
        .save(&session, &request_info(), "127.0.0.1")
        .await
        .unwrap();
    assert!(
        matches!(cookie, rupal_session::SessionCookie::Set { .. }),
        "{cookie:?}"
    );
    // Bad credentials: no login, the error, no redirect.
    let session = manager.start(&request_info(), |_| None).await.unwrap();
    let form = site.login_form(Some(LoginSession {
        manager: manager.clone(),
        session: session.clone(),
    }));
    let mut ctx = context("/user/login", 0);
    let mut post = PhpArray::new();
    post.insert("name", Value::str("admin"));
    post.insert("pass", Value::str("nope"));
    post.insert("form_id", Value::str("user_login_form"));
    post.insert("op", Value::str("Log in"));
    ctx.request.method = "POST".into();
    ctx.request.post = post;
    let mut builder = FormBuilder::new(ctx);
    let mut state = FormState::new();
    let BuildResult::Form(form) = builder.build_form(&form, &mut state).await.unwrap() else {
        panic!()
    };
    assert_eq!(session.uid(), 0);
    assert_eq!(state.errors.len(), 1);
    // The error is on the element (`#errors`), for the theme.
    let name_el = form.get("name").and_then(Value::as_array).unwrap();
    assert!(rupal_form::php::truthy(name_el, "#errors"));
}

/// The `user` log entries of `validateFinal()` and `UserFloodSubscriber`
/// (PHP's rows of `parity/journeys/user/login_block.py`, 2026-12-07).
#[derive(Debug, Default)]
struct LogSpy(std::sync::Mutex<Vec<String>>);

#[async_trait::async_trait]
impl rupal_form::user::LoginLogger for LogSpy {
    async fn notice(&self, message: &str, variables: &[(&str, String)]) {
        let vars: Vec<String> = variables.iter().map(|(k, v)| format!("{k}={v}")).collect();
        self.0
            .lock()
            .unwrap()
            .push(format!("{message} [{}]", vars.join(", ")));
    }
}

async fn failed_login_log(site: &Site) {
    site.conn.drop_table("flood").await.unwrap();
    let spy = Arc::new(LogSpy::default());
    let mut form = site.login_form(None);
    form.logger = Some(spy.clone());
    for (name, pass) in [("admin", "wrong"), ("nobody-here", "x"), ("admin", "admin")] {
        let mut ctx = context("/user/login", 0);
        ctx.request.client_ip = "10.0.0.7".into();
        let mut state = FormState::new();
        state.values.insert("name", Value::str(name));
        state.values.insert("pass", Value::str(pass));
        FormBuilder::new(ctx)
            .submit_form(&form, &mut state)
            .await
            .unwrap();
    }
    assert_eq!(
        *spy.0.lock().unwrap(),
        vec![
            "Login attempt failed for %user. [%user=admin]".to_owned(),
            "Login attempt failed from %ip. [%ip=10.0.0.7]".to_owned(),
            // The next login of the account: one earlier failure blocks the
            // threshold-1 check (`flood_control_skip_clear` is not set).
            "Flood control blocked login attempt for uid %uid from %ip [%uid=1, %ip=10.0.0.7]"
                .to_owned(),
        ]
    );
}

async fn run(conn: Arc<Connection>) {
    make_users(&conn).await;
    let site = Site {
        conn: conn.clone(),
        time: Arc::new(ManualTime::new(T0)),
    };
    let failures = display_cases(&site).await;
    for f in &failures {
        println!("{f}");
    }
    let (n, sub_failures) = submit_cases(&site).await;
    println!(
        "display: {}/3 identical; submissions: {}/{n} identical",
        3 - failures.len(),
        n - sub_failures.len()
    );
    for f in &sub_failures {
        println!("{f}");
    }
    login_session(&site).await;
    failed_login_log(&site).await;
    for t in ["users_field_data", "user__roles", "flood", "sessions"] {
        conn.drop_table(t).await.unwrap();
    }
    assert!(failures.is_empty() && sub_failures.is_empty());
    assert_eq!(n, 15);
}

#[tokio::test]
async fn sqlite_user_forms() {
    run(connect(&sqlite_url("user")).await).await;
}

#[tokio::test]
async fn mysql_user_forms() {
    let Some(url) = rupal_test_support::env("RUPAL_TEST_MYSQL_URL") else {
        return;
    };
    run(connect(&url).await).await;
}

#[allow(dead_code)]
fn _unused(_: PhpArray) {}
