//! Typed form alter hooks: PHP's order of
//! `FormBuilder::prepareForm()` — module implementations of `form_alter`,
//! `form_<base>_alter` and `form_<id>_alter` grouped by module, then the
//! theme's alters per hook — and the form object for `instanceof` checks.

#![allow(clippy::unwrap_used)]

use std::sync::Arc;

use async_trait::async_trait;
use rupal_form::alter::invoke_form_alters;
use rupal_form::{FormAlterArgs, FormContext, FormInterface, FormRequest, FormState};
use rupal_kernel::{CoreExtension, Kernel};
use rupal_php_compat::{PhpArray, Value};

rupal_hook::module!("form_alter_test");

rupal_form::declare_form_alter! {
    /// `hook_form_test_base_form_alter()`.
    pub struct FormTestBaseFormAlter: "form_test_base_form_alter";
}

rupal_form::declare_form_alter! {
    /// `hook_form_test_form_alter()`.
    pub struct FormTestFormAlter: "form_test_form_alter";
}

#[derive(Debug)]
struct TestForm {
    marker: &'static str,
}

#[async_trait]
impl FormInterface for TestForm {
    fn form_id(&self) -> String {
        "test_form".into()
    }

    fn base_form_id(&self) -> Option<String> {
        Some("test_base_form".into())
    }

    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }

    async fn build_form(
        &self,
        form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        Ok(form)
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        Ok(())
    }
}

fn log(args: &mut FormAlterArgs<'_>, entry: &str) {
    rupal_form::php::push(args.form, "#log", Value::str(entry));
}

// Declared in reverse order: the call order must not depend on it.
#[rupal_hook::hook(FormTestFormAlter)]
fn form_test_form_alter(args: &mut FormAlterArgs<'_>) {
    log(args, "module: form_id");
}

#[rupal_hook::hook(FormTestBaseFormAlter)]
fn form_test_base_form_alter(args: &mut FormAlterArgs<'_>) {
    log(args, "module: base");
}

#[rupal_hook::hook(rupal_form::FormAlter)]
fn form_alter(args: &mut FormAlterArgs<'_>) {
    let marker = args.form_object::<TestForm>().map_or("none", |f| f.marker);
    log(args, &format!("module: form ({marker})"));
}

fn theme_form_id(args: &mut FormAlterArgs<'_>) {
    log(args, "theme: form_id");
}

fn theme_form(args: &mut FormAlterArgs<'_>) {
    log(args, "theme: form");
}

rupal_form::theme_form_alter!("test_theme", "form_test_form_alter", theme_form_id);
rupal_form::theme_form_alter!("test_theme", "form_alter", theme_form);
rupal_form::theme_form_alter!("other_theme", "form_alter", theme_form);

fn run(ctx: &FormContext) -> Vec<String> {
    let object = TestForm { marker: "object" };
    let mut form = PhpArray::new();
    let mut state = FormState::default();
    let hooks: Vec<String> = ["form", "form_test_base_form", "form_test_form"]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
    invoke_form_alters(
        &hooks,
        &mut FormAlterArgs {
            form: &mut form,
            state: &mut state,
            form_id: "test_form",
            form_object: &object,
            ctx,
        },
    );
    match form.get("#log") {
        Some(Value::Array(a)) => a.iter().map(|(_, v)| rupal_form::php::to_str(v)).collect(),
        _ => Vec::new(),
    }
}

#[test]
fn modules_then_theme_in_php_order() {
    let kernel = Kernel::boot(CoreExtension::default()).unwrap();
    let snapshot = kernel.install(&["form_alter_test"]).unwrap();
    let mut ctx = FormContext::new(FormRequest::default());
    ctx.hooks = Some(Arc::clone(&snapshot));
    ctx.theme_chain = vec!["test_theme".to_owned()];
    assert_eq!(
        run(&ctx),
        [
            "module: form (object)",
            "module: base",
            "module: form_id",
            "theme: form",
            "theme: form_id",
        ]
    );
}

#[test]
fn disabled_module_and_no_theme_alter_nothing() {
    let kernel = Kernel::boot(CoreExtension::default()).unwrap();
    let mut ctx = FormContext::new(FormRequest::default());
    ctx.hooks = Some(kernel.snapshot());
    assert!(run(&ctx).is_empty());
    ctx.hooks = None;
    ctx.theme_chain = vec!["other_theme".to_owned()];
    assert_eq!(run(&ctx), ["theme: form"]);
}
