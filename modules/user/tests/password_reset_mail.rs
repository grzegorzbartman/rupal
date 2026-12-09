//! The password reset mail against PHP (`tests/fixtures/password_reset_mail.json`,
//! made by `password_reset_mail.php` with the test mail collector and the
//! fixed clock). Runs when `RUPAL_TEST_MYSQL_URL` and `RUPAL_HASH_SALT` are
//! set (the reference site's database and `Settings::getHashSalt()`); the
//! mail is captured by a backend in this test, nothing is written.

use async_trait::async_trait;
use rupal_database::{Connection, ConnectionOptions};
use rupal_hook::{HookRegistry, ModuleName};
use rupal_mail::{MailBackend, MailManager, MailMessage};
use rupal_module_user::mail::{
    MailRequest, load_token_user, mail_base, send_to_user, token_environment,
};
use rupal_module_user::tokens::{generate_hmac, verify_hmac};
use rupal_routing::UrlContext;
use serde_json::Value as Json;
use std::sync::{Arc, Mutex};

use rupal_module_system as _;

#[derive(Debug, Default)]
struct Capture(Mutex<Vec<MailMessage>>);

#[async_trait]
impl MailBackend for Capture {
    async fn mail(&self, message: &MailMessage, _site_mail: &str) -> bool {
        if let Ok(mut m) = self.0.lock() {
            m.push(message.clone());
        }
        true
    }
}

#[tokio::test]
async fn password_reset_mail_matches_php() {
    let (Some(url), Some(salt)) = (
        rupal_test_support::env("RUPAL_TEST_MYSQL_URL"),
        rupal_test_support::env("RUPAL_HASH_SALT"),
    ) else {
        return;
    };
    let raw = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/password_reset_mail.json"
    ))
    .unwrap();
    let fx: Json = serde_json::from_str(&raw).unwrap();
    let time = fx["request_time"].as_i64().unwrap();
    let conn = Arc::new(
        Connection::connect(&url, ConnectionOptions::default())
            .await
            .unwrap(),
    );
    let request = MailRequest {
        routes: None,
        url_context: UrlContext::root("http", "rupal-ref.ddev.site"),
        request_time: time,
        hash_salt: salt.clone(),
        current_uid: 0,
    };
    let env = token_environment(&conn, &request).await.unwrap();
    let account = Arc::new(load_token_user(&conn, 1).await.unwrap().unwrap());

    // user_pass_rehash(): equal to PHP, and PHP's hash verifies here.
    let hmac = generate_hmac(&account, time, &salt);
    assert_eq!(hmac, fx["hmac"].as_str().unwrap());
    assert!(verify_hmac(&account, time, &hmac, 86400, time, &salt));

    let modules = [
        ModuleName::from_static("system").unwrap(),
        ModuleName::from_static("user").unwrap(),
    ];
    let hooks = HookRegistry::build(&modules).unwrap();
    let capture = Arc::new(Capture::default());
    let state = Arc::new(rupal_keyvalue::State::new(Arc::new(
        rupal_keyvalue::DatabaseStorage::new(Arc::clone(&conn), "state"),
    )));
    let mut mails = MailManager::with_core_backends(state, mail_base(&env));
    // system.mail says php_mail on the reference site: capture instead.
    mails.register("php_mail", capture.clone());
    let message = send_to_user(&hooks, &env, &mails, "password_reset", account)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(message.result, Some(true));
    let php = &fx["mail"];
    let headers: Vec<(String, String)> = php["headers"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(k, v)| (k.clone(), v.as_str().unwrap_or_default().to_owned()))
        .collect();
    assert_eq!(message.id, php["id"].as_str().unwrap());
    assert_eq!(message.to, php["to"].as_str().unwrap());
    assert_eq!(message.from, php["from"].as_str().unwrap());
    assert_eq!(message.reply_to.as_deref(), php["reply-to"].as_str());
    assert_eq!(message.langcode, php["langcode"].as_str().unwrap());
    assert_eq!(message.subject, php["subject"].as_str().unwrap());
    assert_eq!(message.formatted_body.as_deref(), php["body"].as_str());
    assert_eq!(message.headers, headers);
    assert_eq!(capture.0.lock().unwrap().len(), 1);
}
