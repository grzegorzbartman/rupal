//! Twig conformance suite: Twig 3.31.1 integration fixtures.
//!
//! The fixtures are copied from `twig/twig` 3.31.1 `tests/Fixtures/**/*.test`
//! (BSD-3-Clause, see `tests/conformance/twig-3.31.1/LICENSE` and `NOTICE`).
//! The PHP sections (`--DATA--`, `--CONFIG--`, `--CONDITION--`) were evaluated
//! once in PHP 8.5 by `tests/conformance/generate.sh`; the result is
//! `<name>.test.json` next to each fixture. This runner parses the `.test`
//! format itself, renders each case with rupal-twig (translator + MiniJinja
//! runtime) and compares the output like `Twig\Test\IntegrationTestCase`
//! (both sides trimmed of `"\n "`).
//!
//! Rules:
//! - A fixture passes when every case passes. It is skipped when its
//!   `--CONDITION--` is false in PHP 8.5 or a case needs a PHP object with
//!   methods (see `data.php`).
//! - A `--EXCEPTION--` fixture passes when rupal-twig fails with an error that
//!   is not an "unsupported" error (class level: the message is not compared).
//! - `tests/conformance/passing.txt` lists the fixtures that pass. The test
//!   fails when one of them fails (no regression) or when the pass count is
//!   below `MIN_PASS`. After a fix, run with `RUPAL_TWIG_CONFORMANCE_BLESS=1`
//!   to rewrite the list, and raise `MIN_PASS`.
//!
//! Print the report: `cargo test -p rupal-twig --test twig_conformance -- --nocapture`.
// The legacy Drupal-theme path: Twig templates of the Drupal source.
#![cfg(feature = "drupal-themes")]
// Test helpers outside #[test] functions are not covered by clippy.toml allow-*-in-tests.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeMap;

use std::path::{Path, PathBuf};

use rupal_twig::{TwigEngine, Value, value_from_json};

/// Minimum number of passing fixtures (the measured result; it may only go up).
const MIN_PASS: usize = 362;

fn conformance_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/conformance")
}

fn fixtures_dir() -> PathBuf {
    conformance_dir().join("twig-3.31.1/Fixtures")
}

// ---------------------------------------------------------------------------
// The .test format
// ---------------------------------------------------------------------------

#[derive(Debug, Default)]
struct Case {
    expect: String,
}

#[derive(Debug, Default)]
struct Fixture {
    message: String,
    templates: Vec<(String, String)>,
    exception: Option<String>,
    cases: Vec<Case>,
}

/// Splits a `.test` file into (marker, body) sections. Markers are
/// `--NAME--` or `--TEMPLATE(name)--` at the start of a line.
fn sections(src: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut pos = 0;
    let bytes = src.as_bytes();
    let mut starts: Vec<(usize, usize, String)> = Vec::new();
    while pos < src.len() {
        let at_line_start = pos == 0 || bytes[pos - 1] == b'\n';
        if at_line_start && src[pos..].starts_with("--") {
            let line_end = src[pos..].find('\n').map_or(src.len(), |n| pos + n);
            let line = src[pos..line_end].trim_end_matches('\r');
            if line.len() > 4 && line.ends_with("--") {
                let name = &line[2..line.len() - 2];
                let head = name.split('(').next().unwrap_or("");
                if matches!(
                    head,
                    "TEST"
                        | "TEMPLATE"
                        | "DATA"
                        | "CONFIG"
                        | "EXPECT"
                        | "EXCEPTION"
                        | "CONDITION"
                        | "DEPRECATION"
                ) {
                    starts.push((pos, pos + line.len(), name.to_string()));
                }
            }
        }
        pos += src[pos..].chars().next().map_or(1, char::len_utf8);
    }
    for (i, (_, body_start, name)) in starts.iter().enumerate() {
        let end = starts.get(i + 1).map_or(src.len(), |n| n.0);
        out.push((name.clone(), src[*body_start..end].to_string()));
    }
    out
}

/// Parses a fixture like `IntegrationTestCase::assembleTests()`.
fn parse_fixture(src: &str) -> Fixture {
    let mut f = Fixture::default();
    let secs = sections(src);
    let has_exception = secs.iter().any(|(n, _)| n == "EXCEPTION");
    for (name, body) in &secs {
        if let Some(tpl) = name.strip_prefix("TEMPLATE") {
            let tpl_name = tpl
                .strip_prefix('(')
                .and_then(|t| t.strip_suffix(')'))
                .filter(|t| !t.is_empty())
                .unwrap_or("index.twig")
                .to_string();
            // In the EXCEPTION form the regex stops before trailing whitespace.
            let body = if has_exception {
                body.trim_end().to_string()
            } else {
                body.clone()
            };
            f.templates.push((tpl_name, body));
            continue;
        }
        match name.as_str() {
            "TEST" => f.message = body.trim().to_string(),
            "EXCEPTION" => f.exception = Some(body.trim().to_string()),
            "EXPECT" => f.cases.push(Case {
                expect: body.trim_matches(['\n', ' ']).to_string(),
            }),
            _ => {}
        }
    }
    if has_exception {
        f.cases = vec![Case::default()];
    } else if let Some((_, last)) = f.templates.last_mut() {
        // parseTemplates() ends the last template at `$`, which (without the
        // D modifier) matches before the final newline: drop one "\n".
        if last.ends_with('\n') {
            last.pop();
        }
    }
    f
}

// ---------------------------------------------------------------------------
// Categories and features that Drupal does not use
// ---------------------------------------------------------------------------

fn category(rel: &str) -> &'static str {
    let parts: Vec<&str> = rel.split('/').collect();
    match (parts.first().copied(), parts.get(1).copied()) {
        (Some("tags"), Some("autoescape")) | (Some("autoescape"), _) => "autoescape",
        (Some("tags"), Some("embed")) => "embed",
        (Some("tags"), Some("sandbox")) => "sandbox",
        (Some("tags"), Some("macro")) | (Some("macros"), _) => "macros",
        (Some("tags"), _) => "tags",
        (Some("filters"), _) => "filters",
        (Some("functions"), _) => "functions",
        (Some("tests"), _) => "tests",
        (Some("operators"), _) => "operators",
        (Some("expressions"), _) => "expressions",
        (Some("exceptions"), _) => "exceptions",
        _ => "other",
    }
}

/// Twig features that no Drupal 12 core template uses (checked with grep over
/// `core/**/*.twig`, see docs/guides/twig.md), and test-harness extensions
/// (`Twig\Tests\TwigTestExtension`). Returns the first match.
fn non_drupal_feature(rel: &str, templates: &[(String, String)]) -> Option<&'static str> {
    if rel.starts_with("tags/use/") || rel.starts_with("tags/sandbox/") {
        return Some(if rel.starts_with("tags/use/") {
            "use tag"
        } else {
            "sandbox tag"
        });
    }
    let patterns: &[(&str, &str)] = &[
        ("{% use ", "use tag"),
        ("{%- use ", "use tag"),
        ("sandbox %}", "sandbox tag"),
        ("sandboxed", "include(sandboxed)"),
        ("{% guard", "guard tag"),
        ("{%- guard", "guard tag"),
        ("{% types", "types tag"),
        ("{% deprecated", "deprecated tag"),
        ("{% cache", "cache tag"),
        ("enum(", "enum()"),
        ("enum_cases(", "enum_cases()"),
        ("template_from_string", "template_from_string()"),
        ("dump(", "dump()"),
        ("§", "test extension"),
        ("_path", "test extension"),
        ("_foo_", "test extension"),
        ("static_call", "test extension"),
        ("magic_call", "test extension"),
        ("attribute_function", "test extension"),
        ("attribute_filter", "test extension"),
        ("attribute_test", "test extension"),
        ("anon_foo", "test extension"),
        ("safe_br", "test extension"),
        ("escape_something", "test extension"),
        ("preserves_safety", "test extension"),
        ("escape_and_nl2br", "test extension"),
        ("multi word", "test extension"),
        ("test_", "test extension"),
        ("throwing_undefined", "test extension"),
        ("deprecated_function", "test extension"),
    ];
    for (_, src) in templates {
        for (needle, feature) in patterns {
            if src.contains(needle) {
                return Some(feature);
            }
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Running
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
enum Outcome {
    Pass,
    Skip(String),
    Fail(String, String),
}

fn engine_for(templates: Vec<(String, String)>, suffix: &str) -> TwigEngine {
    let suffix = suffix.to_string();
    TwigEngine::new(Box::new(move |name: &str| {
        templates
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, s)| format!("{s}{suffix}"))
    }))
}

/// Groups an error message into a failure class.
fn failure_class(msg: &str) -> String {
    let m = msg.replace('\n', " ");
    if let Some(i) = m.find("unsupported") {
        let rest = &m[i..];
        let cut = [" (line", " (in ", " (needs"]
            .iter()
            .filter_map(|c| rest.find(c))
            .min()
            .unwrap_or(rest.len());
        return rest[..cut]
            .chars()
            .take(60)
            .collect::<String>()
            .trim()
            .to_string();
    }
    for key in [
        "unknown filter",
        "unknown test",
        "unknown function",
        "unknown method",
    ] {
        if m.contains(key) {
            let detail = m
                .split(key)
                .nth(1)
                .and_then(|r| r.split(['(', ')']).next())
                .unwrap_or("")
                .trim()
                .trim_start_matches(':')
                .trim();
            let detail: String = detail.chars().take(30).collect();
            return format!("{key}: {detail}");
        }
    }
    if m.contains("syntax error") {
        let detail = m
            .split("syntax error:")
            .nth(1)
            .unwrap_or("")
            .split(" (in ")
            .next()
            .unwrap_or("")
            .trim();
        return format!(
            "minijinja syntax error: {}",
            detail.chars().take(50).collect::<String>()
        );
    }
    if let Some(i) = m.find("translate: ") {
        let rest = &m[i + 11..];
        let cut = rest.find(" (line").unwrap_or(rest.len());
        let short: String = rest[..cut].chars().take(50).collect();
        return format!("translate: {short}");
    }
    let short: String = m.chars().take(60).collect();
    format!("error: {short}")
}

fn render_case(
    f: &Fixture,
    case_index: usize,
    data: &serde_json::Value,
    config: &serde_json::Value,
) -> Result<String, String> {
    let suffix = " ".repeat(case_index);
    let mut engine = engine_for(f.templates.clone(), &suffix);
    match config.get("autoescape") {
        Some(serde_json::Value::Bool(false)) => engine.set_auto_escape(false),
        Some(serde_json::Value::String(s)) => engine.set_auto_escape_strategy(s),
        _ => {}
    }
    engine.add_global("global", Value::from("global"));
    let data = value_from_json(data);
    // IntegrationTestCase: $twig->addGlobal('global', 'global').
    let mut pairs: Vec<(Value, Value)> = vec![(Value::from("global"), Value::from("global"))];
    if data.kind() == minijinja::value::ValueKind::Map {
        for k in data.try_iter().map_err(|e| e.to_string())? {
            let v = data.get_item(&k).map_err(|e| e.to_string())?;
            pairs.retain(|(pk, _)| pk != &k);
            pairs.push((k, v));
        }
    }
    let ctx = Value::from_pairs(pairs);
    let out = engine
        .render("index.twig", ctx)
        .map_err(|e| format!("{e:#}"))?;
    // Compile every template too (PHP loads all of them before rendering).
    for (name, src) in &f.templates {
        TwigEngine::compile_check(name, src)?;
    }
    Ok(out.trim_matches(['\n', ' ']).to_string())
}

/// EXCEPTION fixtures that fail in Twig only because the integration tests use
/// `strict_variables: true` (Drupal: false), with the PHP output when the
/// option is off (`strict_variables_off.json`, made by `strict_off.php`).
fn strict_only() -> BTreeMap<String, String> {
    let path = conformance_dir().join("strict_variables_off.json");
    let json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    json.as_object()
        .unwrap()
        .iter()
        .map(|(k, v)| (k.clone(), v["output"].as_str().unwrap().to_string()))
        .collect()
}

fn run_fixture(
    rel: &str,
    f: &Fixture,
    json: &serde_json::Value,
    strict_off_output: Option<&str>,
) -> Outcome {
    if json["condition"] == serde_json::Value::Bool(false) {
        return Outcome::Skip("condition false in PHP 8.5".into());
    }
    let outputs = json["outputs"].as_array().cloned().unwrap_or_default();
    if outputs.len() != f.cases.len() {
        return Outcome::Fail(
            "runner: case count".into(),
            format!(
                "{rel}: {} cases, {} data entries",
                f.cases.len(),
                outputs.len()
            ),
        );
    }
    for (i, (case, out)) in f.cases.iter().zip(outputs.iter()).enumerate() {
        if let Some(reason) = out["skip"].as_str() {
            let reason = reason.split(':').take(2).collect::<Vec<_>>().join(":");
            return Outcome::Skip(reason);
        }
        let result = render_case(f, i, &out["data"], &out["config"]);
        match (&f.exception, result) {
            // A strict_variables-only exception: rendering PHP's output with the
            // option off (Drupal's setting) passes, and so does an error.
            (Some(_), Ok(actual)) if strict_off_output.is_some() => {
                let expected = strict_off_output.unwrap_or_default();
                if actual != expected {
                    return Outcome::Fail(
                        "output mismatch (strict_variables off)".into(),
                        format!("case {i}\n--- expected\n{expected}\n--- actual\n{actual}"),
                    );
                }
            }
            (Some(_), Ok(_)) => {
                return Outcome::Fail(
                    "expected an exception, rendered".into(),
                    format!("case {i}"),
                );
            }
            (Some(_), Err(e)) if e.contains("unsupported") => {
                return Outcome::Fail(failure_class(&e), e);
            }
            (Some(_), Err(_)) => {}
            (None, Err(e)) => return Outcome::Fail(failure_class(&e), e),
            (None, Ok(actual)) => {
                if actual != case.expect {
                    return Outcome::Fail(
                        "output mismatch".into(),
                        format!(
                            "case {i}\n--- expected\n{}\n--- actual\n{actual}",
                            case.expect
                        ),
                    );
                }
            }
        }
    }
    Outcome::Pass
}

fn collect(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            collect(&p, out);
        } else if p.extension().is_some_and(|e| e == "test") {
            out.push(p);
        }
    }
}

#[derive(Default, Clone, Copy)]
struct Tally {
    total: usize,
    skipped: usize,
    passed: usize,
}

impl Tally {
    fn add(&mut self, o: &Outcome) {
        self.total += 1;
        match o {
            Outcome::Pass => self.passed += 1,
            Outcome::Skip(_) => self.skipped += 1,
            Outcome::Fail(..) => {}
        }
    }

    fn row(&self, name: &str) -> String {
        let run = self.total - self.skipped;
        let rate = if run == 0 {
            0.0
        } else {
            self.passed as f64 * 100.0 / run as f64
        };
        format!(
            "| {name:<32} | {:>5} | {:>4} | {:>4} | {:>4} | {rate:>5.1} % |",
            self.total,
            self.skipped,
            self.passed,
            run - self.passed
        )
    }
}

#[test]
fn twig_conformance_suite() {
    let mut files = Vec::new();
    collect(&fixtures_dir(), &mut files);
    assert!(files.len() >= 488, "fixtures missing: {}", files.len());
    let verbose = std::env::var("RUPAL_TWIG_CONFORMANCE_VERBOSE").is_ok();

    let mut by_cat: BTreeMap<&str, Tally> = BTreeMap::new();
    let mut drupal = Tally::default();
    let mut non_drupal: BTreeMap<&str, Tally> = BTreeMap::new();
    let mut overall = Tally::default();
    let mut classes: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut skips: BTreeMap<String, usize> = BTreeMap::new();
    let mut passing: Vec<String> = Vec::new();

    let strict = strict_only();
    let base = fixtures_dir();
    for path in &files {
        let rel = path
            .strip_prefix(&base)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        let src = std::fs::read_to_string(path).unwrap();
        let fixture = parse_fixture(&src);
        let json_path = PathBuf::from(format!("{}.json", path.display()));
        let json: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&json_path).unwrap()).unwrap();
        let outcome = std::panic::catch_unwind(|| {
            run_fixture(&rel, &fixture, &json, strict.get(&rel).map(String::as_str))
        })
        .unwrap_or_else(|_| Outcome::Fail("runner panic".into(), rel.clone()));
        overall.add(&outcome);
        by_cat.entry(category(&rel)).or_default().add(&outcome);
        let feature = if strict.contains_key(&rel) {
            Some("strict_variables (Drupal: off)")
        } else {
            non_drupal_feature(&rel, &fixture.templates)
        };
        match feature {
            Some(feat) => non_drupal.entry(feat).or_default().add(&outcome),
            None => drupal.add(&outcome),
        }
        match &outcome {
            Outcome::Pass => passing.push(rel.clone()),
            Outcome::Skip(r) => *skips.entry(r.clone()).or_default() += 1,
            Outcome::Fail(class, detail) => {
                classes.entry(class.clone()).or_default().push(rel.clone());
                if verbose {
                    let scope = if feature.is_some() { "other" } else { "drupal" };
                    eprintln!(
                        "FAIL {rel} ({scope}) [{}] {class}\n{detail}\n",
                        fixture.message
                    );
                }
            }
        }
    }

    let header = "| category                         | total | skip | pass | fail |  rate   |\n\
                  |----------------------------------|------:|-----:|-----:|-----:|--------:|";
    let mut report = String::new();
    report.push_str("\nTwig 3.31.1 conformance (rupal-twig)\n\n");
    report.push_str(header);
    report.push('\n');
    for (cat, t) in &by_cat {
        report.push_str(&t.row(cat));
        report.push('\n');
    }
    report.push_str(&overall.row("ALL"));
    report.push_str("\n\nDrupal-relevant subset vs. features Drupal core does not use\n\n");
    report.push_str(header);
    report.push('\n');
    report.push_str(&drupal.row("drupal-relevant"));
    report.push('\n');
    for (feat, t) in &non_drupal {
        report.push_str(&t.row(&format!("not used: {feat}")));
        report.push('\n');
    }
    report.push_str("\nSkipped (reason: fixtures)\n");
    for (r, n) in &skips {
        report.push_str(&format!("  {n:>3}  {r}\n"));
    }
    let mut sorted: Vec<(&String, &Vec<String>)> = classes.iter().collect();
    sorted.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then(a.0.cmp(b.0)));
    report.push_str("\nFailure classes (fixtures: class, first examples)\n");
    for (class, list) in sorted.iter().take(40) {
        let ex: Vec<&str> = list.iter().take(3).map(String::as_str).collect();
        report.push_str(&format!(
            "  {:>3}  {class}   [{}]\n",
            list.len(),
            ex.join(", ")
        ));
    }
    println!("{report}");

    let list_path = conformance_dir().join("passing.txt");
    if std::env::var("RUPAL_TWIG_CONFORMANCE_BLESS").is_ok() {
        std::fs::write(&list_path, passing.join("\n") + "\n").unwrap();
    }
    let expected = std::fs::read_to_string(&list_path).unwrap_or_default();
    let regressions: Vec<&str> = expected
        .lines()
        .filter(|l| !l.is_empty() && !passing.iter().any(|p| p == l))
        .collect();
    assert!(
        regressions.is_empty(),
        "conformance regressions (fixtures in passing.txt that fail now): {regressions:?}"
    );
    assert!(
        passing.len() >= MIN_PASS,
        "conformance pass count {} is below MIN_PASS {MIN_PASS}",
        passing.len()
    );
}
