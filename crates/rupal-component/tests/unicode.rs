// Integration test helpers unwrap fixture data.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::cmp::Ordering;

use common::{Report, bytes, cases, load, text};
use rupal_component::unicode;

fn str_cases(function: &str, f: fn(&str) -> String) {
    let fixture = load("unicode");
    let mut r = Report::new(&format!("Unicode::{function}"));
    for c in cases(&fixture, function) {
        let input = text(&c["in"]).unwrap();
        r.check(&input, f(&input), text(&c["out"]).unwrap());
    }
    r.finish();
}

#[test]
fn ucfirst_lcfirst_ucwords() {
    str_cases("ucfirst", unicode::ucfirst);
    str_cases("lcfirst", unicode::lcfirst);
    str_cases("ucwords", unicode::ucwords);
}

#[test]
fn truncate() {
    let f = load("unicode");
    let mut r = Report::new("Unicode::truncate");
    for c in cases(&f, "truncate") {
        let input = text(&c["in"]).unwrap();
        let max = c["max_length"].as_i64().unwrap();
        let ws = c["wordsafe"].as_bool().unwrap();
        let el = c["add_ellipsis"].as_bool().unwrap();
        let min = c["min_wordsafe_length"].as_i64().unwrap();
        r.check(
            (&input, max, ws, el, min),
            unicode::truncate(&input, max, ws, el, min),
            text(&c["out"]).unwrap(),
        );
    }
    r.finish();
}

#[test]
fn truncate_bytes() {
    let f = load("unicode");
    let mut r = Report::new("Unicode::truncateBytes");
    for c in cases(&f, "truncate_bytes") {
        let input = bytes(&c["in"]);
        let len = usize::try_from(c["len"].as_u64().unwrap()).unwrap();
        r.check(
            (&input, len),
            unicode::truncate_bytes(&input, len).to_vec(),
            bytes(&c["out"]),
        );
    }
    r.finish();
}

#[test]
fn validate_utf8() {
    let f = load("unicode");
    let mut r = Report::new("Unicode::validateUtf8");
    for c in cases(&f, "validate_utf8") {
        let input = bytes(&c["in"]);
        r.check(
            &input,
            unicode::validate_utf8(&input),
            c["out"].as_bool().unwrap(),
        );
    }
    r.finish();
}

#[test]
fn strcasecmp() {
    let f = load("unicode");
    let mut r = Report::new("Unicode::strcasecmp");
    for c in cases(&f, "strcasecmp") {
        let (a, b) = (text(&c["a"]).unwrap(), text(&c["b"]).unwrap());
        let want = match c["out"].as_i64().unwrap() {
            n if n < 0 => Ordering::Less,
            0 => Ordering::Equal,
            _ => Ordering::Greater,
        };
        r.check((&a, &b), unicode::strcasecmp(&a, &b), want);
    }
    r.finish();
}

#[test]
fn bom_and_convert() {
    let f = load("unicode");
    let mut r = Report::new("Unicode::encodingFromBOM");
    for c in cases(&f, "encoding_from_bom") {
        let input = bytes(&c["in"]);
        let want = c["out"].as_str().map(str::to_owned);
        r.check(
            &input,
            unicode::encoding_from_bom(&input).map(str::to_owned),
            want,
        );
    }
    r.finish();
    let mut r = Report::new("Unicode::convertToUtf8");
    for c in cases(&f, "convert_to_utf8") {
        let input = bytes(&c["in"]);
        let enc = c["encoding"].as_str().unwrap();
        let want = match &c["out"] {
            serde_json::Value::Bool(false) => None,
            other => Some(text(other).unwrap()),
        };
        r.check((&input, enc), unicode::convert_to_utf8(&input, enc), want);
    }
    r.finish();
}
