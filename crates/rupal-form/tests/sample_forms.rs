//! Sample forms built by PHP's `FormBuilder` (`tests/fixtures/forms.json`,
//! cases `sample_*`): GET display and POST submissions (valid, invalid, too
//! long, form validation error, a `#limit_validation_errors` button that
//! rebuilds, no button). Rust builds the same raw form and compares the
//! processed form array (key order included, build IDs masked), the form
//! state (errors, values, storage, flags, redirect), the handler log and the
//! messenger.

#![allow(clippy::unwrap_used, clippy::panic, clippy::expect_used)]

mod common;

use rupal_form::{BuildResult, FormBuilder, FormRequest, FormState, MemoryMessenger, Messenger};
use rupal_php_compat::{PhpArray, Value};
use rupal_render::php_json::array_to_json;
use serde_json::{Value as Json, json};
use std::sync::{Arc, Mutex};

fn state_json(s: &FormState) -> Json {
    json!({
        "errors": array_to_json(&s.errors_array()),
        "values": array_to_json(&s.values),
        "storage": array_to_json(&s.storage),
        "triggering_element": s.triggering_element.as_ref().and_then(|t| rupal_form::php::get(t, "#name")).map(rupal_form::php::to_str),
        "submitted": s.submitted,
        "executed": s.executed,
        "rebuild": s.rebuild,
        "programmed": s.programmed,
        "process_input": s.process_input,
        "cached": s.is_cached(),
        "redirect": s.redirect.as_ref().map(|u| match &u.target {
            rupal_routing::UrlTarget::Route { name, parameters } => json!({"__url": {"route": name.as_str(), "params": array_to_json(parameters)}}),
            rupal_routing::UrlTarget::Unrouted { uri, .. } => json!({"__url": {"uri": uri}}),
        }),
    })
}

fn messages_json(m: &dyn Messenger) -> Json {
    let mut o = serde_json::Map::new();
    for (k, list) in m.delete_all() {
        o.insert(
            k,
            Json::Array(
                list.iter()
                    .map(rupal_render::php_json::value_to_json)
                    .collect(),
            ),
        );
    }
    Json::Object(o)
}

#[tokio::test]
async fn sample_forms_match_php() {
    let fixture = common::load("forms.json");
    let mut passed = 0;
    let mut total = 0;
    let mut failures = Vec::new();
    for case in fixture["cases"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        if !name.starts_with("sample_") {
            continue;
        }
        total += 1;
        let log = Arc::new(Mutex::new(Vec::new()));
        let method = case["method"].as_str().unwrap();
        let mut post = PhpArray::new();
        if method == "POST" {
            post = common::array(&case["input"]);
            post.insert("form_id", Value::str(case["form_id"].as_str().unwrap()));
            post.insert("form_build_id", Value::str("form-posted-build-id"));
        }
        let request = FormRequest {
            method: method.into(),
            request_uri: "/rupal-form-test".into(),
            post,
            ..FormRequest::default()
        };
        let messenger = Arc::new(MemoryMessenger::default());
        let mut ctx = common::sample_context(request, log.clone());
        ctx.messenger = messenger.clone();
        ctx.url = Some(Arc::new(|u: &rupal_routing::Url| match &u.target {
            rupal_routing::UrlTarget::Route { name, .. } if name.as_str() == "user.login" => {
                Some("http://rupal-ref.ddev.site/user/login".into())
            }
            _ => None,
        }));
        let form_obj = common::SampleForm {
            id: case["form_id"].as_str().unwrap().into(),
            build: common::array(&case["build"]),
            log: log.clone(),
        };
        let mut builder = FormBuilder::new(ctx);
        let mut state = FormState::new();
        let result = builder.build_form(&form_obj, &mut state).await;
        let mut diffs = Vec::new();
        match result {
            Err(e) => diffs.push(format!("error {e}")),
            Ok(BuildResult::Form(form)) => {
                let php = common::canon(&case["form"]);
                let rust = common::canon(&array_to_json(&form));
                if let Some(d) = common::first_diff(&php, &rust) {
                    diffs.push(format!("form: {d}"));
                }
            }
            Ok(BuildResult::Response(r)) => {
                let php = &case["enforced_response"];
                if php.is_null() {
                    diffs.push(format!("unexpected response {r:?}"));
                } else if php["status"] != json!(r.status)
                    || php["location"].as_str() != r.location.as_deref()
                {
                    diffs.push(format!("response php {php} rust {r:?}"));
                }
            }
        }
        let php_state = &case["state"];
        let rust_state = state_json(&state);
        for key in [
            "errors",
            "values",
            "storage",
            "triggering_element",
            "submitted",
            "executed",
            "rebuild",
            "programmed",
            "process_input",
            "cached",
            "redirect",
        ] {
            let a = common::canon(&php_state[key]);
            let b = common::canon(&rust_state[key]);
            if a != b {
                diffs.push(format!(
                    "state.{key}: {}",
                    common::first_diff(&a, &b).unwrap_or_default()
                ));
            }
        }
        let rust_log: Vec<String> = log.lock().unwrap().clone();
        if json!(rust_log) != case["log"] {
            diffs.push(format!("log php {} rust {rust_log:?}", case["log"]));
        }
        let m = messages_json(messenger.as_ref());
        if common::canon(&m) != common::canon(&case["messages"]) {
            diffs.push(format!("messages php {} rust {m}", case["messages"]));
        }
        if diffs.is_empty() {
            passed += 1;
        } else {
            failures.push(format!("{name}:\n  {}", diffs.join("\n  ")));
        }
    }
    println!("sample forms: {passed}/{total} identical");
    for f in &failures {
        println!("{f}");
    }
    assert_eq!(total, 8);
    assert!(failures.is_empty(), "{} failures", failures.len());
}

/// `ImageButton::valueCallback()`: a browser posts `name.x`/`name.y` for an
/// image button (`name_x` in the input), which makes it the triggering
/// element, not the first button (the Field
/// UI cog buttons).
#[tokio::test]
async fn image_button_is_triggered_by_its_coordinates() {
    let build = |name: &str| {
        let mut b = PhpArray::new();
        b.insert("#type", Value::str("image_button"));
        b.insert("#name", Value::str(name));
        b.insert("#src", Value::str("cog.svg"));
        b.insert("#limit_validation_errors", Value::Array(PhpArray::new()));
        b.insert("#submit", Value::Array(PhpArray::new()));
        Value::Array(b)
    };
    let mut form = PhpArray::new();
    form.insert("first_settings_edit", build("first_settings_edit"));
    form.insert("second_settings_edit", build("second_settings_edit"));
    for (posted, expected) in [
        ("second_settings_edit_x", "second_settings_edit"),
        ("first_settings_edit_x", "first_settings_edit"),
    ] {
        let mut post = PhpArray::new();
        post.insert(posted, Value::str("5"));
        post.insert(posted.replace("_x", "_y").as_str(), Value::str("5"));
        post.insert("form_id", Value::str("rupal_image_button"));
        post.insert("form_build_id", Value::str("form-posted-build-id"));
        let request = FormRequest {
            method: "POST".into(),
            request_uri: "/rupal-form-test".into(),
            post,
            ..FormRequest::default()
        };
        let log = Arc::new(Mutex::new(Vec::new()));
        let ctx = common::sample_context(request, log.clone());
        let form_obj = common::SampleForm {
            id: "rupal_image_button".into(),
            build: form.clone(),
            log,
        };
        let mut state = FormState::new();
        FormBuilder::new(ctx)
            .build_form(&form_obj, &mut state)
            .await
            .unwrap();
        let name = state
            .triggering_element
            .as_ref()
            .map(|t| rupal_form::php::str_of(t, "#name"));
        assert_eq!(name.as_deref(), Some(expected), "{posted}");
    }
}
