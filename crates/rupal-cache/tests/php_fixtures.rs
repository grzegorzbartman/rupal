//! Golden fixtures from PHP 8.5 (`reference/fixtures/cache-metadata.php`).
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use rupal_cache::{CacheableMetadata, MaxAge, build_tags, merge_contexts, merge_tags};
use serde_json::Value;

fn fixtures() -> Value {
    serde_json::from_str(include_str!("fixtures/metadata.json")).unwrap()
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|s| s.as_str().unwrap().to_string())
        .collect()
}

fn lists(v: &Value) -> Vec<Vec<String>> {
    v.as_array().unwrap().iter().map(strings).collect()
}

fn meta(v: &Value) -> CacheableMetadata {
    serde_json::from_value(v.clone()).unwrap()
}

#[test]
fn merge_tags_and_contexts_match_php() {
    let f = fixtures();
    for name in ["merge_tags", "merge_contexts"] {
        let cases = f[name].as_array().unwrap();
        for case in cases {
            let input = lists(&case["input"]);
            let slices = input.iter().map(Vec::as_slice);
            let got = if name == "merge_tags" {
                merge_tags(slices)
            } else {
                merge_contexts(slices)
            };
            assert_eq!(got, strings(&case["output"]), "{name}: {case}");
        }
        assert_eq!(cases.len(), 200);
    }
}

#[test]
fn merge_max_ages_match_php() {
    for case in fixtures()["merge_max_ages"].as_array().unwrap() {
        let ages = case["input"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| MaxAge::from_php(v.as_i64().unwrap()).unwrap());
        let got = MaxAge::merge_all(ages);
        assert_eq!(got.to_php(), case["output"].as_i64().unwrap(), "{case}");
    }
}

#[test]
fn build_tags_match_php() {
    for case in fixtures()["build_tags"].as_array().unwrap() {
        let suffixes: Vec<String> = case["suffixes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().map_or_else(|| v.to_string(), str::to_string))
            .collect();
        let got = build_tags(
            case["prefix"].as_str().unwrap(),
            &suffixes,
            case["glue"].as_str().unwrap(),
        );
        assert_eq!(got, strings(&case["output"]), "{case}");
    }
}

#[test]
fn metadata_merge_matches_php() {
    for case in fixtures()["metadata_merge"].as_array().unwrap() {
        let got = meta(&case["a"]).merge(&meta(&case["b"]));
        assert_eq!(got, meta(&case["output"]), "{case}");
    }
}

#[test]
fn metadata_add_matches_php() {
    for case in fixtures()["metadata_add"].as_array().unwrap() {
        let mut m = meta(&case["start"]);
        m.add_tags(&strings(&case["add_tags"]))
            .add_contexts(&strings(&case["add_contexts"]))
            .merge_max_age(MaxAge::from_php(case["merge_max_age"].as_i64().unwrap()).unwrap());
        assert_eq!(m, meta(&case["output"]), "{case}");
    }
}
