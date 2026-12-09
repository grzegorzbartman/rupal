//! Golden fixture tests for `diff` (`Diff`, `DiffFormatter`, `WordLevelDiff`).

// Helpers outside #[test] functions unwrap fixture data.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{Report, cases, load};
use rupal_component::diff::{Diff, DiffFormatter, DiffOp, WordLevelDiff};
use serde_json::{Value as J, json};

fn strings(v: &J) -> Vec<String> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|s| s.as_str().unwrap().to_owned())
        .collect()
}

fn ops_json(ops: &[DiffOp]) -> J {
    J::Array(
        ops.iter()
            .map(|o| {
                json!([
                    o.kind.as_str(),
                    o.orig.as_ref().map_or(json!(false), |v| json!(v)),
                    o.closing.as_ref().map_or(json!(false), |v| json!(v)),
                ])
            })
            .collect(),
    )
}

#[test]
fn diff_ops_match_php() {
    let fixture = load("diff");
    let mut report = Report::new("Diff::getEdits");
    for case in cases(&fixture, "diff") {
        let (from, to) = (strings(&case["from"]), strings(&case["to"]));
        let diff = Diff::new(&from, &to);
        report.check((&from, &to), ops_json(diff.edits()), case["ops"].clone());
    }
    report.finish();
}

#[test]
fn diff_formatter_matches_php() {
    let fixture = load("diff");
    let mut report = Report::new("DiffFormatter::format");
    for case in cases(&fixture, "diff") {
        let (from, to) = (strings(&case["from"]), strings(&case["to"]));
        let diff = Diff::new(&from, &to);
        for f in case["formatted"].as_array().unwrap() {
            let formatter = DiffFormatter {
                leading_context_lines: f[0].as_u64().unwrap() as usize,
                trailing_context_lines: f[1].as_u64().unwrap() as usize,
                show_header: f[2].as_bool().unwrap(),
            };
            report.check(
                (&from, &to, &f[0], &f[1]),
                formatter.format(&diff),
                f[3].as_str().unwrap().to_owned(),
            );
        }
    }
    report.finish();
}

#[test]
fn word_level_diff_matches_php() {
    let fixture = load("diff");
    let mut report = Report::new("WordLevelDiff edits/orig/closing");
    for case in cases(&fixture, "diff") {
        for w in case["words"].as_array().unwrap() {
            let (orig, closing) = (strings(&w[0]), strings(&w[1]));
            let d = WordLevelDiff::new(&orig, &closing);
            report.check(
                (&orig, &closing),
                (ops_json(d.edits()), d.orig(), d.closing()),
                (w[2].clone(), strings(&w[3]), strings(&w[4])),
            );
        }
    }
    report.finish();
}
