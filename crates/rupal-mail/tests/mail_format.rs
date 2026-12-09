//! `MailFormatHelper::htmlToText()`/`wrapMail()` against PHP 12
//! (`tests/fixtures/mail_format.json`, made by `mail_format.php`).

use rupal_mail::format::{MailBase, html_to_text, wrap_mail};
use serde_json::Value as Json;

fn s(v: &Json) -> &str {
    v.as_str().unwrap_or_default()
}

fn protocols() -> rupal_component::url_helper::AllowedProtocols {
    rupal_component::url_helper::AllowedProtocols::new([
        "http", "https", "ftp", "news", "nntp", "tel", "telnet", "mailto", "irc", "ssh", "sftp",
        "webcal", "rtsp",
    ])
}

#[test]
fn mail_format_matches_php() {
    let raw = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/mail_format.json"
    ))
    .unwrap();
    let fx: Json = serde_json::from_str(&raw).unwrap();
    let base = MailBase {
        base_url: s(&fx["base_url"]).to_owned(),
        base_path: s(&fx["base_path"]).to_owned(),
    };
    let protocols = protocols();
    let mut total = 0;
    let mut failures = Vec::new();
    for case in fx["html"].as_array().unwrap() {
        total += 1;
        let got = html_to_text(s(&case["in"]), None, &base, &protocols);
        if got != s(&case["out"]) {
            failures.push(format!(
                "html {:?}\n  php:  {:?}\n  rust: {got:?}",
                case["in"], case["out"]
            ));
        }
    }
    for case in fx["html_allowed"].as_array().unwrap() {
        total += 1;
        let allowed: Vec<&str> = case["allowed"].as_array().unwrap().iter().map(s).collect();
        let got = html_to_text(s(&case["in"]), Some(&allowed), &base, &protocols);
        if got != s(&case["out"]) {
            failures.push(format!(
                "html {:?} allowed {allowed:?}\n  php:  {:?}\n  rust: {got:?}",
                case["in"], case["out"]
            ));
        }
    }
    for case in fx["wrap"].as_array().unwrap() {
        total += 1;
        let got = wrap_mail(s(&case["in"]), s(&case["indent"]));
        if got != s(&case["out"]) {
            failures.push(format!(
                "wrap {:?} indent {:?}\n  php:  {:?}\n  rust: {got:?}",
                case["in"], case["indent"], case["out"]
            ));
        }
    }
    eprintln!(
        "mail format: {}/{total} cases equal",
        total - failures.len()
    );
    assert!(total >= 60);
    assert!(
        failures.is_empty(),
        "{} of {total} differ:\n{}",
        failures.len(),
        failures.join("\n")
    );
}
