// Integration test helpers unwrap fixture data.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{Report, bytes, cases, error_class, load, php, text};
use rupal_component::url_helper::{self, AllowedProtocols};
use rupal_php_compat::{PhpArray, Value};
use serde_json::Value as J;

fn array(v: &J) -> PhpArray {
    match php(v) {
        Value::Array(a) => a,
        other => panic!("not an array: {other:?}"),
    }
}

fn protocols(v: &J) -> AllowedProtocols {
    AllowedProtocols::new(
        v.as_array()
            .unwrap()
            .iter()
            .map(|p| p.as_str().unwrap().to_owned()),
    )
}

#[test]
fn build_query() {
    let f = load("url_helper");
    let mut r = Report::new("UrlHelper::buildQuery");
    for c in cases(&f, "build_query") {
        let q = array(&c["in"]);
        r.check(&q, url_helper::build_query(&q), text(&c["out"]).unwrap());
    }
    r.finish();
}

#[test]
fn filter_query_parameters() {
    let f = load("url_helper");
    let mut r = Report::new("UrlHelper::filterQueryParameters");
    for c in cases(&f, "filter_query_parameters") {
        let q = array(&c["in"]);
        let exclude: Vec<String> = array(&c["exclude"])
            .iter()
            .map(|(_, v)| match v {
                Value::String(s) => String::from_utf8(s.clone()).unwrap(),
                Value::Int(i) => i.to_string(),
                other => panic!("{other:?}"),
            })
            .collect();
        let ex: Vec<&str> = exclude.iter().map(String::as_str).collect();
        r.check(
            (&q, &exclude),
            url_helper::filter_query_parameters(&q, &ex),
            array(&c["out"]),
        );
    }
    r.finish();
}

#[test]
fn parse() {
    let f = load("url_helper");
    let mut r = Report::new("UrlHelper::parse");
    for c in cases(&f, "parse") {
        let input = text(&c["in"]).unwrap();
        let want = array(&c["out"]);
        let got = url_helper::parse(&input);
        let mut got_array = PhpArray::new();
        got_array.insert("path", got.path.as_deref().map_or(Value::Null, Value::str));
        got_array.insert("query", Value::Array(got.query));
        got_array.insert("fragment", Value::str(&got.fragment));
        r.check(&input, got_array, want);
    }
    r.finish();
}

#[test]
fn encode_path() {
    let f = load("url_helper");
    let mut r = Report::new("UrlHelper::encodePath");
    for c in cases(&f, "encode_path") {
        let input = text(&c["in"]).unwrap();
        r.check(
            &input,
            url_helper::encode_path(&input),
            text(&c["out"]).unwrap(),
        );
    }
    r.finish();
}

#[test]
fn is_external() {
    let f = load("url_helper");
    let p = protocols(&f["protocols"]);
    let mut r = Report::new("UrlHelper::isExternal");
    for c in cases(&f, "is_external") {
        let input = text(&c["in"]).unwrap();
        r.check(
            &input,
            url_helper::is_external(&input, &p),
            c["out"].as_bool().unwrap(),
        );
    }
    r.finish();
}

#[test]
fn is_valid() {
    let f = load("url_helper");
    let mut r = Report::new("UrlHelper::isValid");
    for c in cases(&f, "is_valid") {
        let input = text(&c["in"]).unwrap();
        let abs = c["absolute"].as_bool().unwrap();
        r.check(
            (&input, abs),
            url_helper::is_valid(&input, abs),
            c["out"].as_bool().unwrap(),
        );
    }
    r.finish();
}

#[test]
fn external_is_local() {
    let f = load("url_helper");
    let mut r = Report::new("UrlHelper::externalIsLocal");
    for c in cases(&f, "external_is_local") {
        let url = text(&c["url"]).unwrap();
        let base = text(&c["base_url"]).unwrap();
        let want = match error_class(&c["out"]) {
            Some(e) => {
                assert_eq!(e, "InvalidArgumentException");
                None
            }
            None => Some(c["out"].as_bool().unwrap()),
        };
        r.check(
            (&url, &base),
            url_helper::external_is_local(&url, &base).ok(),
            want,
        );
    }
    r.finish();
}

#[test]
fn filter_bad_protocol_and_strip() {
    let f = load("url_helper");
    let mut r = Report::new("UrlHelper::filterBadProtocol");
    for c in cases(&f, "filter_bad_protocol") {
        let input = text(&c["in"]).unwrap();
        let p = protocols(&c["protocols"]);
        r.check(
            (&input, &p),
            url_helper::filter_bad_protocol(&input, &p),
            text(&c["out"]).unwrap(),
        );
    }
    r.finish();
    let mut r = Report::new("UrlHelper::stripDangerousProtocols");
    for c in cases(&f, "strip_dangerous_protocols") {
        let input = text(&c["in"]).unwrap();
        let p = protocols(&c["protocols"]);
        r.check(
            (&input, &p),
            url_helper::strip_dangerous_protocols(&input, &p),
            text(&c["out"]).unwrap(),
        );
    }
    r.finish();
}

#[test]
fn compress_and_uncompress() {
    let f = load("url_helper");
    let mut r = Report::new("UrlHelper::compressQueryParameter");
    for c in cases(&f, "compress_query_parameter") {
        let input = bytes(&c["in"]);
        let got = url_helper::compress_query_parameter(&input);
        let want = c["out"].as_str().unwrap().to_owned();
        // flate2 runs on the C zlib: the same bytes as
        // PHP's gzcompress(), which aggregate URLs need.
        r.check(&input, got, want);
    }
    r.finish();
    let mut r = Report::new("UrlHelper::uncompressQueryParameter");
    for c in cases(&f, "uncompress_query_parameter") {
        let input = c["in"].as_str().unwrap();
        r.check(
            input,
            url_helper::uncompress_query_parameter(input),
            bytes(&c["out"]),
        );
    }
    r.finish();
}
