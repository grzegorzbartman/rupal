//! Shared helpers for the golden fixture tests (fixtures from `generate.php`).

#![allow(dead_code)]

use rupal_php_compat::{ArrayKey, PhpArray, Value};
use serde_json::Value as J;

/// Loads `tests/fixtures/<name>.json`.
pub fn load(name: &str) -> J {
    let path = format!("{}/tests/fixtures/{name}.json", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(&path).unwrap();
    serde_json::from_str(&text).unwrap()
}

/// The cases of one function in a fixture.
pub fn cases<'a>(fixture: &'a J, function: &str) -> &'a Vec<J> {
    fixture[function].as_array().unwrap()
}

/// A PHP string: a JSON string or `{"__bytes": "<hex>"}`.
pub fn bytes(v: &J) -> Vec<u8> {
    match v {
        J::String(s) => s.as_bytes().to_vec(),
        J::Object(o) if o.contains_key("__bytes") => {
            let hex = o["__bytes"].as_str().unwrap();
            (0..hex.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
                .collect()
        }
        other => panic!("not a PHP string: {other}"),
    }
}

/// A PHP string that must be UTF-8 (`None` for invalid UTF-8 input).
pub fn text(v: &J) -> Option<String> {
    String::from_utf8(bytes(v)).ok()
}

/// Decodes the tagged JSON encoding of `enc()` in `generate.php`.
pub fn php(v: &J) -> Value {
    match v {
        J::Null => Value::Null,
        J::Bool(b) => Value::Bool(*b),
        J::Number(n) => match n.as_i64() {
            Some(i) => Value::Int(i),
            None => Value::Float(n.as_f64().unwrap()),
        },
        J::String(s) => Value::str(s),
        J::Object(o) if o.contains_key("__a") => {
            let mut a = PhpArray::new();
            for pair in o["__a"].as_array().unwrap() {
                let key = match &pair[0] {
                    J::Number(n) => ArrayKey::Int(n.as_i64().unwrap()),
                    J::String(s) => ArrayKey::str(s),
                    other => panic!("bad key {other}"),
                };
                a.insert(key, php(&pair[1]));
            }
            Value::Array(a)
        }
        J::Object(o) if o.contains_key("__bytes") => Value::String(bytes(v)),
        other => panic!("unknown encoding: {other}"),
    }
}

/// `{"__error": "Class"}` in a fixture output.
pub fn error_class(v: &J) -> Option<&str> {
    v.get("__error").and_then(J::as_str)
}

/// Debug text cut to 300 characters.
fn short(v: impl std::fmt::Debug) -> String {
    let s = format!("{v:?}");
    if s.chars().count() > 600 {
        format!("{}...", s.chars().take(600).collect::<String>())
    } else {
        s
    }
}

/// Collects failures of one function and prints the pass rate.
pub struct Report {
    name: String,
    total: usize,
    failures: Vec<String>,
    accepted: Vec<String>,
}

impl Report {
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            total: 0,
            failures: Vec::new(),
            accepted: Vec::new(),
        }
    }

    /// Records one case.
    pub fn check<T: PartialEq + std::fmt::Debug>(
        &mut self,
        input: impl std::fmt::Debug,
        got: T,
        want: T,
    ) {
        self.total += 1;
        if got != want {
            self.failures.push(format!(
                "input {}\n   got  {}\n   want {}",
                short(input),
                short(got),
                short(want)
            ));
        }
    }

    /// Records a case with a documented, accepted difference.
    pub fn accept(&mut self, input: impl std::fmt::Debug, reason: &str) {
        self.total += 1;
        self.accepted.push(format!("{}: {reason}", short(input)));
    }

    /// Prints the pass rate and fails the test on any unexpected difference.
    pub fn finish(self) {
        let passed = self.total - self.failures.len() - self.accepted.len();
        eprintln!(
            "PASSRATE {}: {passed}/{} pass, {} accepted differences",
            self.name,
            self.total,
            self.accepted.len()
        );
        for a in &self.accepted {
            eprintln!("  accepted: {a}");
        }
        if !self.failures.is_empty() {
            let shown: Vec<_> = self.failures.iter().take(60).cloned().collect();
            panic!(
                "{}: {} of {} cases differ from PHP:\n{}",
                self.name,
                self.failures.len(),
                self.total,
                shown.join("\n")
            );
        }
    }
}
