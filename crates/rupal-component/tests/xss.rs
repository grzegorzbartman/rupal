// Integration test helpers unwrap fixture data.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{Report, bytes, cases, load, text};
use rupal_component::url_helper::AllowedProtocols;
use rupal_component::xss;
use serde_json::Value as J;

fn tags(v: &J) -> Option<Vec<String>> {
    v.as_array()
        .map(|a| a.iter().map(|t| t.as_str().unwrap().to_owned()).collect())
}

fn run(function: &str, protocols: &AllowedProtocols, admin: bool) {
    let f = load("xss");
    let mut r = Report::new(&format!("Xss::{function}"));
    for c in cases(&f, function) {
        let input = bytes(&c["in"]);
        let want = text(&c["out"]).unwrap();
        let got = if admin {
            xss::filter_bytes(&input, Some(xss::ADMIN_TAGS), protocols)
        } else {
            let t = tags(&c["tags"]);
            let t_ref: Option<Vec<&str>> =
                t.as_ref().map(|v| v.iter().map(String::as_str).collect());
            xss::filter_bytes(&input, t_ref.as_deref(), protocols)
        };
        r.check(String::from_utf8_lossy(&input), got, want);
    }
    r.finish();
}

#[test]
fn filter() {
    let f = load("xss");
    let p = AllowedProtocols::new(
        f["protocols"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p.as_str().unwrap().to_owned()),
    );
    run("filter", &p, false);
    run("filter_admin", &p, true);
}

#[test]
fn filter_with_default_protocols() {
    run(
        "filter_default_protocols",
        &AllowedProtocols::default(),
        false,
    );
}

#[test]
fn filter_str_api() {
    let p = AllowedProtocols::default();
    assert_eq!(
        xss::filter(
            "<a href=\"javascript:x\" onclick=\"y\">z</a><script>",
            None,
            &p
        ),
        "<a href=\"x\">z</a>"
    );
    assert_eq!(
        xss::filter_admin("<p class=\"c\">x</p>", &p),
        "<p class=\"c\">x</p>"
    );
}
