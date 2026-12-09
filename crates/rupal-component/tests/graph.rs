//! Golden fixture tests for `graph::search_and_sort` (`Graph::searchAndSort()`).

// Helpers outside #[test] functions unwrap fixture data.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::Report;
use indexmap::IndexMap;
use rupal_component::graph::search_and_sort;
use rupal_php_compat::ArrayKey;
use serde_json::Value as J;

fn key(v: &J) -> ArrayKey {
    match v {
        J::Number(n) => ArrayKey::Int(n.as_i64().unwrap()),
        J::String(s) => ArrayKey::str(s),
        other => panic!("bad key {other}"),
    }
}

fn pairs(v: &J) -> IndexMap<ArrayKey, J> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|p| (key(&p[0]), p[1].clone()))
        .collect()
}

type Out = Vec<(
    ArrayKey,
    Vec<(ArrayKey, J)>,
    Vec<(ArrayKey, J)>,
    ArrayKey,
    i64,
)>;

#[test]
fn search_and_sort_matches_php() {
    let fixture = common::load("graph");
    let mut report = Report::new("Graph::searchAndSort");
    for case in common::cases(&fixture, "searchAndSort") {
        let input: IndexMap<ArrayKey, IndexMap<ArrayKey, J>> = case["input"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| (key(&p[0]), pairs(&p[1])))
            .collect();
        let got: Out = search_and_sort(input)
            .into_iter()
            .map(|(k, v)| {
                (
                    k,
                    v.paths.into_iter().collect(),
                    v.reverse_paths.into_iter().collect(),
                    v.component,
                    v.weight,
                )
            })
            .collect();
        let want: Out = case["output"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| {
                let d = &p[1];
                (
                    key(&p[0]),
                    pairs(&d["paths"]).into_iter().collect(),
                    pairs(&d["reverse_paths"]).into_iter().collect(),
                    key(&d["component"]),
                    d["weight"].as_i64().unwrap(),
                )
            })
            .collect();
        report.check(&case["input"], got, want);
    }
    report.finish();
}
