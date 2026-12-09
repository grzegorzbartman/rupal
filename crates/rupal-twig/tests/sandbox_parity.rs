//! Twig sandbox parity with Drupal's `TwigSandboxPolicy`.
//!
//! Golden data: `tests/fixtures/sandbox/sandbox.json`, made by
//! `tests/fixtures/sandbox/generate.sh` in PHP Drupal 12.0.0-rc1:
//! - `render`: inline templates (`#type => inline_template`) with the probe
//!   object `RupalSandboxProbe`; the output, or the `SecurityError` message;
//! - `policy`: `TwigSandboxPolicy::checkMethodAllowed()` with default and
//!   custom `twig_sandbox_allowed_*` settings.
//!
//! `Probe` below is the Rust twin of the PHP class in `generate.php`.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;

use rupal_twig::{
    Attribute, SandboxPolicy, TwigEngine, TwigObject, TwigReturn, Value, security_error_message,
};

#[derive(Debug)]
struct Probe {
    name: String,
    owner: Option<Arc<Probe>>,
}

impl TwigObject for Probe {
    fn php_class(&self) -> &str {
        "RupalSandboxProbe"
    }

    fn property(&self, name: &str) -> Option<Value> {
        (name == "title").then(|| Value::from("Public title"))
    }

    fn methods(&self) -> &[&'static str] {
        &[
            "__construct",
            "id",
            "label",
            "bundle",
            "get",
            "getOwner",
            "getOwnerName",
            "hasField",
            "isPublished",
            "toString",
            "__toString",
            "delete",
            "save",
            "setTitle",
            "access",
            "summary",
        ]
    }

    fn twig_allowed(&self, method: &str) -> bool {
        method.eq_ignore_ascii_case("summary")
    }

    fn call(&self, method: &str, args: &[Value]) -> Result<TwigReturn, minijinja::Error> {
        let arg = |i: usize| args.get(i).map(|v| v.to_string()).unwrap_or_default();
        Ok(TwigReturn::Value(match method {
            "id" => Value::from(7),
            "label" => Value::from(self.name.clone()),
            "bundle" => Value::from("article"),
            "get" => Value::from(format!("field:{}", arg(0))),
            "getOwner" => {
                return Ok(match &self.owner {
                    Some(o) => TwigReturn::Object(o.clone()),
                    None => TwigReturn::Value(Value::from(())),
                });
            }
            "getOwnerName" => Value::from(
                self.owner
                    .as_ref()
                    .map(|o| o.name.clone())
                    .unwrap_or_default(),
            ),
            "hasField" => Value::from(arg(0) == "body"),
            "isPublished" => Value::from(true),
            "toString" => Value::from(format!("probe:{}", self.name)),
            "__toString" => Value::from(format!("Probe {}", self.name)),
            "delete" => Value::from("DELETED"),
            "save" => Value::from("SAVED"),
            "access" => Value::from(true),
            "summary" => Value::from(format!("summary of {}", self.name)),
            other => {
                return Err(minijinja::Error::new(
                    minijinja::ErrorKind::UnknownMethod,
                    other.to_string(),
                ));
            }
        }))
    }
}

fn golden() -> serde_json::Value {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/sandbox/sandbox.json"
    );
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn probe() -> Arc<Probe> {
    Arc::new(Probe {
        name: "Probe".into(),
        owner: Some(Arc::new(Probe {
            name: "Owner".into(),
            owner: None,
        })),
    })
}

#[test]
fn inline_templates_match_php_sandbox() {
    let data = golden();
    let cases = data["render"].as_array().unwrap();
    assert!(cases.len() >= 25);
    let mut failures = Vec::new();
    let (mut allowed, mut forbidden) = (0, 0);
    for case in cases {
        let template = case["template"].as_str().unwrap().to_string();
        let tpl = template.clone();
        let engine = TwigEngine::new(Box::new(move |name: &str| {
            (name == "inline").then(|| tpl.clone())
        }));
        let ctx = Value::from_pairs(vec![
            (Value::from("probe"), engine.host_object(probe())),
            (
                Value::from("attributes"),
                Value::from_object(Attribute::from_value(&Value::from(()))),
            ),
        ]);
        let result = engine.render("inline", ctx);
        if case["allowed"].as_bool().unwrap() {
            allowed += 1;
            match result {
                Ok(out) if out == case["output"].as_str().unwrap() => {}
                other => failures.push(format!(
                    "{template}: expected {}, got {other:?}",
                    case["output"]
                )),
            }
        } else {
            forbidden += 1;
            let expected = case["error"].as_str().unwrap();
            match &result {
                Err(e) if security_error_message(e).as_deref() == Some(expected) => {}
                other => failures.push(format!(
                    "{template}: expected SecurityError {expected:?}, got {other:?}"
                )),
            }
        }
    }
    println!("sandbox render parity: {allowed} allowed + {forbidden} forbidden cases");
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn policy_matches_php_settings() {
    let data = golden();
    let settings = data["settings"].as_object().unwrap();
    let list = |v: &serde_json::Value| -> Option<Vec<String>> {
        v.as_array()
            .map(|a| a.iter().map(|s| s.as_str().unwrap().to_string()).collect())
    };
    #[derive(Debug)]
    struct AttributeTwin;
    impl TwigObject for AttributeTwin {
        fn php_class(&self) -> &str {
            "Drupal\\Core\\Template\\Attribute"
        }
        fn methods(&self) -> &[&'static str] {
            &["addClass"]
        }
        fn call(&self, _m: &str, _a: &[Value]) -> Result<TwigReturn, minijinja::Error> {
            Ok(TwigReturn::Value(Value::from(())))
        }
    }
    let probe = probe();
    let mut failures = Vec::new();
    let checks = data["policy"].as_array().unwrap();
    for c in checks {
        let s = &settings[c["settings"].as_str().unwrap()];
        let policy = SandboxPolicy::from_settings(
            list(&s["twig_sandbox_allowed_classes"]),
            list(&s["twig_sandbox_allowed_methods"]),
            list(&s["twig_sandbox_allowed_prefixes"]),
        );
        let obj: &dyn TwigObject = if c["class"] == "RupalSandboxProbe" {
            probe.as_ref()
        } else {
            &AttributeTwin
        };
        let method = c["method"].as_str().unwrap();
        let got = policy.check_method_allowed(obj, method);
        let ok = match (c["allowed"].as_bool().unwrap(), &got) {
            (true, Ok(())) => true,
            // PHP reaches ReflectionMethod for a method that does not exist and
            // throws ReflectionException. Templates never get there (Twig
            // resolves the method first); Rupal reports a SecurityError: both
            // forbid the call.
            (false, Err(_))
                if c["error"]
                    .as_str()
                    .is_some_and(|m| m.starts_with("ReflectionException")) =>
            {
                true
            }
            (false, Err(e)) => Some(e.to_string().as_str()) == c["error"].as_str(),
            _ => false,
        };
        if !ok {
            failures.push(format!("{c}: got {got:?}"));
        }
    }
    println!("sandbox policy parity: {} checks", checks.len());
    assert!(failures.is_empty(), "{failures:#?}");
}
