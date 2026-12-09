// Integration test helpers unwrap fixture data.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{Report, cases, load, text};
use rupal_component::html;

/// Inputs where the masterminds/html5 parse tree differs from the HTML5
/// tree construction algorithm (html5ever). PHP output is the masterminds
/// tree; each entry says what the HTML5 spec does instead.
const PARSER_DIFFERENCES: &[(&str, &str)] = &[
    (
        "<p><div>x</div></p>",
        "HTML5 makes an empty <p> for the stray </p>",
    ),
    ("</p>", "HTML5 makes an empty <p> for a stray </p>"),
    (
        "a & b < c > d \" e ' f",
        "masterminds drops a lone '<'; HTML5 keeps it as text (&lt;)",
    ),
    (
        "<p>&#x1F600; &#0; &#128;</p>",
        "masterminds drops &#0; and &#128;; HTML5 gives U+FFFD and U+20AC",
    ),
    (
        "<![CDATA[raw]]>",
        "HTML5 makes a bogus comment <!--[CDATA[raw]]-->",
    ),
    ("<table><td>1</td></table>", "HTML5 inserts <tbody><tr>"),
    (
        "<table><tr><td>1</td></tr></table>",
        "HTML5 inserts <tbody>",
    ),
    ("<td>cell</td>", "HTML5 drops a cell outside a table"),
    (
        "<tr><td>x</td></tr>",
        "HTML5 drops table rows outside a table",
    ),
    (
        "<b><i>x</b>y</i>",
        "HTML5 adoption agency reopens <i> for y",
    ),
    ("<a><a>x</a></a>", "HTML5 closes the first <a>"),
    (
        "<em>a<strong>b</em>c</strong>",
        "HTML5 adoption agency reopens <strong> for c",
    ),
    ("<h1>a<h2>b</h2></h1>", "HTML5 closes <h1> before <h2>"),
    (
        "<head><meta charset=\"utf-8\"></head>x",
        "HTML5 ignores <head> in body",
    ),
    (
        "<html><body>inner</body></html>",
        "HTML5 merges <html>/<body> into the existing ones",
    ),
    (
        "<body class=\"c\">x</body>",
        "HTML5 merges the attributes into the existing <body>",
    ),
    (
        "<frameset><frame></frameset>",
        "HTML5 ignores <frameset> after body content",
    ),
    ("<image src=\"x\">", "HTML5 renames <image> to <img>"),
    (
        "<template><p>x</p></template>",
        "html5ever keeps template content in a separate fragment",
    ),
    (
        "<pre>\nline</pre>",
        "HTML5 drops the first newline after <pre>",
    ),
    (
        "<pre>\n\nline</pre>",
        "HTML5 drops the first newline after <pre>",
    ),
];

fn known_difference(input: &str) -> Option<&'static str> {
    PARSER_DIFFERENCES
        .iter()
        .find(|(i, _)| *i == input)
        .map(|(_, why)| *why)
}

#[test]
fn normalize() {
    let f = load("html_normalize");
    let mut r = Report::new("Html::normalize");
    for c in cases(&f, "normalize") {
        let input = text(&c["in"]).unwrap();
        let want = text(&c["out"]).unwrap();
        let got = html::normalize(&input);
        match known_difference(&input) {
            Some(why) if got != want => r.accept(format!("{input} -> {got}"), why),
            _ => r.check(&input, got, want),
        }
    }
    r.finish();
}

#[test]
fn transform_root_relative_urls_to_absolute() {
    let f = load("html_normalize");
    let mut r = Report::new("Html::transformRootRelativeUrlsToAbsolute");
    for c in cases(&f, "transform_root_relative_urls_to_absolute") {
        let input = text(&c["in"]).unwrap();
        let base = c["scheme_and_host"].as_str().unwrap();
        let want = text(&c["out"]).unwrap();
        let got = html::transform_root_relative_urls_to_absolute(&input, base);
        match known_difference(&input) {
            Some(why) if got != want => r.accept(format!("{input} -> {got}"), why),
            _ => r.check((&input, base), got, want),
        }
    }
    r.finish();
}
