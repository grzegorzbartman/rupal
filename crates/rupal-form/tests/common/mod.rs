//! Shared helpers of the rupal-form fixture tests.

#![allow(dead_code, clippy::unwrap_used, clippy::panic, clippy::expect_used)]

use regex::Regex;
use rupal_form::{FormContext, FormInterface, FormRequest, FormState, Result};
use rupal_php_compat::{PhpArray, Value};
use rupal_render::php_json::{array_to_json, value_from_json};
use serde_json::Value as Json;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

pub fn load(name: &str) -> Json {
    serde_json::from_str(&std::fs::read_to_string(fixtures().join(name)).unwrap()).unwrap()
}

pub fn array(j: &Json) -> PhpArray {
    match value_from_json(j) {
        Value::Array(a) => a,
        _ => PhpArray::new(),
    }
}

/// Masks random build IDs (and their `Html::getId()` form).
pub fn mask(s: &str) -> String {
    let re = Regex::new(r"(?i)form-[a-z0-9_-]{30,43}").unwrap();
    re.replace_all(s, "form-BUILD_ID").into_owned()
}

/// Pretty JSON with PHP's empty-array form (`[]`), masked.
pub fn canon(j: &Json) -> String {
    fn norm(j: &Json) -> Json {
        match j {
            Json::Object(o) if o.is_empty() => Json::Array(Vec::new()),
            Json::Object(o) => Json::Object(o.iter().map(|(k, v)| (k.clone(), norm(v))).collect()),
            Json::Array(a) => Json::Array(a.iter().map(norm).collect()),
            other => other.clone(),
        }
    }
    mask(&serde_json::to_string_pretty(&norm(j)).unwrap())
}

/// The first differing line of two texts, with context.
pub fn first_diff(php: &str, rust: &str) -> Option<String> {
    let a: Vec<&str> = php.lines().collect();
    let b: Vec<&str> = rust.lines().collect();
    for i in 0..a.len().max(b.len()) {
        if a.get(i) != b.get(i) {
            let from = i.saturating_sub(4);
            return Some(format!(
                "line {i}\n  php:  {:?}\n  rust: {:?}\n  context php: {:?}",
                a.get(i),
                b.get(i),
                &a[from..(i + 2).min(a.len())]
            ));
        }
    }
    None
}

pub fn php_json(a: &PhpArray) -> Json {
    array_to_json(a)
}

/// `RupalFormSample` of the fixture script.
pub struct SampleForm {
    pub id: String,
    pub build: PhpArray,
    pub log: Arc<Mutex<Vec<String>>>,
}

#[async_trait::async_trait]
impl FormInterface for SampleForm {
    fn form_id(&self) -> String {
        self.id.clone()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _: &mut FormState,
        _: &FormContext,
    ) -> Result<PhpArray> {
        for (k, v) in self.build.iter() {
            form.insert(k.clone(), v.clone());
        }
        Ok(form)
    }

    async fn validate_form(
        &self,
        _: &mut PhpArray,
        state: &mut FormState,
        _: &FormContext,
    ) -> Result<()> {
        self.log.lock().unwrap().push("validateForm".into());
        if state.get_value("title") == Some(&Value::str("invalid")) {
            state.set_error_by_name("title", Value::str("Title may not be \"invalid\"."))?;
        }
        Ok(())
    }

    async fn submit_form(
        &self,
        _: &mut PhpArray,
        state: &mut FormState,
        _: &FormContext,
    ) -> Result<()> {
        self.log.lock().unwrap().push("submitForm".into());
        let title = state.get_value("title").cloned().unwrap_or(Value::Null);
        state.set("submitted_title", title);
        state.set_redirect("user.login", PhpArray::new());
        Ok(())
    }
}

/// A context with the sample callbacks registered.
pub fn sample_context(request: FormRequest, log: Arc<Mutex<Vec<String>>>) -> FormContext {
    let mut ctx = FormContext::new(request);
    let mut callbacks = rupal_form::FormCallbacks::with_core();
    callbacks.exists("RupalFormSample::exists", |v| v == "taken");
    let l = log.clone();
    callbacks.handler("RupalFormSample::previewSubmit", move |_, state| {
        l.lock().unwrap().push("previewSubmit".into());
        state.rebuild = true;
        Ok(())
    });
    let l = log;
    callbacks.element_validate("RupalFormSample::elementValidate", move |el, state, _| {
        let parents = rupal_form::php::implode_parents(&rupal_form::php::parents(el));
        l.lock().unwrap().push(format!("elementValidate:{parents}"));
        if rupal_form::php::get(el, "#value") == Some(&Value::str("bad")) {
            state.set_error(el, Value::str("Element value is bad."))?;
        }
        Ok(())
    });
    ctx.callbacks = Arc::new(callbacks);
    // The reference site runs default_admin (ThemeHooks::elementInfoAlter()).
    let mut info = (*ctx.element_info).clone();
    rupal_form::element_info::default_admin_alter(&mut info);
    ctx.element_info = Arc::new(info);
    ctx
}
