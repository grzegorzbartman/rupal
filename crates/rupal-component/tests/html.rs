// Integration test helpers unwrap fixture data.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{Report, bytes, cases, load, text};
use rupal_component::{crypt, html};

#[test]
fn escape() {
    let f = load("html");
    let mut r = Report::new("Html::escape");
    for c in cases(&f, "escape") {
        let input = bytes(&c["in"]);
        let want = c["out"].as_str().unwrap().to_owned();
        match std::str::from_utf8(&input) {
            Ok(s) => r.check(s, html::escape(s), want.clone()),
            Err(_) => r.check(&input, html::escape_bytes(&input), want),
        }
    }
    r.finish();
}

#[test]
fn decode_entities() {
    let f = load("html");
    let mut r = Report::new("Html::decodeEntities");
    for c in cases(&f, "decode_entities") {
        let input = text(&c["in"]).unwrap();
        r.check(
            &input,
            html::decode_entities(&input),
            text(&c["out"]).unwrap(),
        );
    }
    r.finish();
}

#[test]
fn clean_css_identifier() {
    let f = load("html");
    let mut r = Report::new("Html::cleanCssIdentifier");
    for c in cases(&f, "clean_css_identifier") {
        let Some(input) = text(&c["in"]) else {
            // Invalid UTF-8: PHP preg_replace() fails and returns ''. Rust
            // takes &str, so this input cannot reach the function.
            r.accept(
                bytes(&c["in"]),
                "invalid UTF-8 input is not representable as &str",
            );
            continue;
        };
        let filter: Vec<(String, String)> = match &c["filter"] {
            serde_json::Value::Null => html::DEFAULT_CSS_IDENTIFIER_FILTER
                .iter()
                .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()))
                .collect(),
            f => f["__a"]
                .as_array()
                .unwrap()
                .iter()
                .map(|p| (p[0].as_str().unwrap().to_owned(), text(&p[1]).unwrap()))
                .collect(),
        };
        let filter_ref: Vec<(&str, &str)> = filter
            .iter()
            .map(|(a, b)| (a.as_str(), b.as_str()))
            .collect();
        r.check(
            (&input, &filter),
            html::clean_css_identifier(&input, &filter_ref),
            text(&c["out"]).unwrap(),
        );
    }
    r.finish();
}

#[test]
fn get_id_and_get_class() {
    let f = load("html");
    let mut r = Report::new("Html::getId");
    for c in cases(&f, "get_id") {
        let input = text(&c["in"]).unwrap();
        r.check(&input, html::get_id(&input), text(&c["out"]).unwrap());
    }
    r.finish();
    let mut r = Report::new("Html::getClass");
    for c in cases(&f, "get_class") {
        let input = text(&c["in"]).unwrap();
        r.check(&input, html::get_class(&input), text(&c["out"]).unwrap());
    }
    r.finish();
}

#[test]
fn get_unique_id_sequence() {
    let f = load("html");
    let mut r = Report::new("Html::getUniqueId");
    let mut ids = html::HtmlIds::new();
    for c in cases(&f, "get_unique_id") {
        if c["reset"].as_bool().unwrap() {
            ids.reset_seen_ids();
        }
        let input = c["in"].as_str().unwrap();
        r.check(
            input,
            ids.get_unique_id(input),
            c["out"].as_str().unwrap().to_owned(),
        );
    }
    r.finish();
}

#[test]
fn get_unique_id_ajax_has_random_suffix() {
    let mut ids = html::HtmlIds::new();
    ids.set_is_ajax(true);
    let a = ids.get_unique_id("test-unique-id1");
    let b = ids.get_unique_id("test-unique-id1");
    // 8 random bytes = 11 base64url characters.
    assert!(a.starts_with("test-unique-id1--") && a.len() == "test-unique-id1--".len() + 11);
    assert_ne!(a, b);
}

#[test]
fn crypt_hashes() {
    let f = load("crypt");
    let mut r = Report::new("Crypt::hashBase64");
    for c in cases(&f, "hash_base64") {
        let input = bytes(&c["in"]);
        r.check(
            &input,
            crypt::hash_base64(&input),
            c["out"].as_str().unwrap().to_owned(),
        );
    }
    r.finish();
    let mut r = Report::new("Crypt::hmacBase64");
    for c in cases(&f, "hmac_base64") {
        let (data, key) = (bytes(&c["data"]), bytes(&c["key"]));
        r.check(
            (&data, &key),
            crypt::hmac_base64(&data, &key),
            c["out"].as_str().unwrap().to_owned(),
        );
    }
    r.finish();
}
