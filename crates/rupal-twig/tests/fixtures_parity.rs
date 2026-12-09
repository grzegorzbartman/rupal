//! Spike S1: render 20 core templates and compare with PHP Twig output.
//!
//! Fixtures: `tests/fixtures/<name>.json` (input) and `<name>.html` (PHP output,
//! made by `tests/fixtures/generate.sh`). Templates are copies of the core
//! templates in `tests/fixtures/templates/`.

// Test helpers outside #[test] functions are not covered by clippy.toml allow-*-in-tests.
#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};

use rupal_twig::{TwigEngine, value_from_json};

fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn engine() -> TwigEngine {
    let dir = fixtures_dir().join("templates");
    TwigEngine::new(Box::new(move |name: &str| {
        // Drupal resolves 'block.html.twig' and '@module/x.html.twig' through the
        // theme registry; the fixtures keep one file for each basename.
        let base = name.rsplit('/').next().unwrap_or(name);
        std::fs::read_to_string(dir.join(base)).ok()
    }))
}

/// Collapses each whitespace run to one space and removes whitespace between tags.
fn normalize(html: &str) -> String {
    let collapsed = html.split_whitespace().collect::<Vec<_>>().join(" ");
    collapsed.replace("> <", "><").trim().to_string()
}

struct Outcome {
    name: String,
    exact: bool,
    normalized: bool,
    detail: String,
}

fn run_case(engine: &TwigEngine, json_path: &Path) -> Outcome {
    let name = json_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("?")
        .to_string();
    let case: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(json_path).unwrap()).unwrap();
    let source = case["source"].as_str().unwrap();
    let template = source.rsplit('/').next().unwrap();
    let expected = std::fs::read_to_string(json_path.with_extension("html")).unwrap();
    let vars = value_from_json(&case["vars"]);
    match engine.render(template, vars) {
        Ok(actual) => {
            let exact = actual == expected;
            let normalized = normalize(&actual) == normalize(&expected);
            let detail = if normalized {
                String::new()
            } else {
                format!(
                    "\n  expected: {}\n  actual:   {}",
                    normalize(&expected),
                    normalize(&actual)
                )
            };
            Outcome {
                name,
                exact,
                normalized,
                detail,
            }
        }
        Err(e) => Outcome {
            name,
            exact: false,
            normalized: false,
            detail: format!("\n  error: {e:#}"),
        },
    }
}

/// Synthetic probes for Twig features that the 20 core templates do not use.
/// Each listed case has a known gap.
/// None now: s1-loops (`loop.parent`, `{% with ... only %}`) is identical since
/// conformance round 2.
const SEMANTIC_KNOWN_GAPS: &[&str] = &[];

#[test]
fn semantic_probes_match_php() {
    let dir = fixtures_dir().join("semantics");
    let tpl_dir = dir.join("templates");
    let engine = TwigEngine::new(Box::new(move |name: &str| {
        std::fs::read_to_string(tpl_dir.join(name.rsplit('/').next().unwrap_or(name))).ok()
    }));
    let mut cases: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    cases.sort();
    let mut report = String::new();
    let mut unexpected = Vec::new();
    for p in &cases {
        let o = run_case(&engine, p);
        let status = if o.exact {
            "IDENTICAL"
        } else if o.normalized {
            "EQUAL-NORMALIZED"
        } else {
            "FAIL"
        };
        report.push_str(&format!("{status:17} {}{}\n", o.name, o.detail));
        let known = SEMANTIC_KNOWN_GAPS.contains(&o.name.as_str());
        if o.normalized == known {
            unexpected.push(o.name);
        }
    }
    println!("{report}");
    assert!(
        unexpected.is_empty(),
        "unexpected result for {unexpected:?}\n{report}"
    );
}

#[test]
fn twenty_core_templates_match_php() {
    let engine = engine();
    let mut cases: Vec<PathBuf> = std::fs::read_dir(fixtures_dir())
        .unwrap()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    cases.sort();
    assert_eq!(cases.len(), 20, "spike S1 uses 20 fixtures");
    let outcomes: Vec<Outcome> = cases.iter().map(|p| run_case(&engine, p)).collect();
    let mut report = String::new();
    for o in &outcomes {
        let status = match (o.exact, o.normalized) {
            (true, _) => "IDENTICAL",
            (false, true) => "EQUAL-NORMALIZED",
            _ => "FAIL",
        };
        report.push_str(&format!("{status:17} {}{}\n", o.name, o.detail));
    }
    let exact = outcomes.iter().filter(|o| o.exact).count();
    let normalized = outcomes.iter().filter(|o| o.normalized).count();
    println!("{report}identical: {exact}/20, equal after normalization: {normalized}/20");
    assert_eq!(normalized, 20, "{report}");
}
