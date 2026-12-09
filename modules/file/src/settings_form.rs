//! `FileFormHooks::formSystemFileSystemSettingsAlter()` and
//! `FileFormHooks:settingsSubmit`: the "Sanitize
//! filenames" settings (`file.settings:filename_sanitization`) on the file
//! system form of system.

use rupal_form::php::t;
use rupal_form::{FormAlterArgs, FormCallbacks, FormContext, FormState};
use rupal_page::config_form::{self, ConfigFormEnv};
use rupal_php_compat::{PhpArray, Value};

/// The name of the submit handler (`static::class . ':settingsSubmit'`).
pub const SETTINGS_SUBMIT: &str = "Drupal\\file\\Hook\\FileFormHooks:settingsSubmit";

fn el(pairs: &[(&str, Value)]) -> Value {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    Value::Array(a)
}

fn checkbox(title: &str, default: Value, description: Option<&str>) -> Value {
    let mut pairs = vec![
        ("#type", Value::str("checkbox")),
        ("#title", t(title, &[])),
        ("#default_value", default),
    ];
    if let Some(d) = description {
        pairs.push(("#description", t(d, &[])));
    }
    el(&pairs)
}

/// The alter. The defaults come from `file.settings`, which the form
/// object read.
#[rupal_hook::hook(rupal_module_system::settings_forms::FormSystemFileSystemSettingsAlter)]
pub fn form_system_file_system_settings_alter(args: &mut FormAlterArgs<'_>) {
    let settings = args
        .form_object::<rupal_module_system::settings_forms::FileSystemForm>()
        .map(|f| f.file_settings.clone())
        .unwrap_or_default();
    let get = |k: &str| {
        settings
            .get("filename_sanitization")
            .and_then(Value::as_array)
            .and_then(|a| a.get(k))
            .cloned()
            .unwrap_or(Value::Null)
    };
    let mut details = PhpArray::new();
    details.insert("#type", Value::str("details"));
    details.insert("#title", t("Sanitize filenames", &[]));
    details.insert(
        "#description",
        t(
            "These settings only apply to new files as they are uploaded. Changes here do not affect existing file names.",
            &[],
        ),
    );
    details.insert("#open", Value::Bool(true));
    details.insert("#tree", Value::Bool(true));
    let mut options = PhpArray::new();
    options.insert("-", t("Dash (-)", &[]));
    options.insert("_", t("Underscore (_)", &[]));
    details.insert(
        "replacement_character",
        el(&[
            ("#type", Value::str("select")),
            ("#title", t("Replacement character", &[])),
            ("#default_value", get("replacement_character")),
            ("#options", Value::Array(options)),
            (
                "#description",
                t(
                    "Used when replacing whitespace, replacing non-alphanumeric characters or transliterating unknown characters.",
                    &[],
                ),
            ),
        ]),
    );
    details.insert(
        "transliterate",
        checkbox(
            "Transliterate",
            get("transliterate"),
            Some(
                "Transliteration replaces any characters that are not alphanumeric, underscores, periods or hyphens with the replacement character. It ensures filenames only contain ASCII characters. It is recommended to keep transliteration enabled.",
            ),
        ),
    );
    details.insert(
        "replace_whitespace",
        checkbox(
            "Replace whitespace with the replacement character",
            get("replace_whitespace"),
            None,
        ),
    );
    details.insert(
        "replace_non_alphanumeric",
        checkbox(
            "Replace non-alphanumeric characters with the replacement character",
            get("replace_non_alphanumeric"),
            Some(
                "Alphanumeric characters, dots <span aria-hidden=\"true\">(.)</span>, underscores <span aria-hidden=\"true\">(_)</span> and dashes <span aria-hidden=\"true\">(-)</span> are preserved.",
            ),
        ),
    );
    details.insert(
        "deduplicate_separators",
        checkbox(
            "Replace sequences of dots, underscores and/or dashes with the replacement character",
            get("deduplicate_separators"),
            None,
        ),
    );
    details.insert(
        "lowercase",
        checkbox("Convert to lowercase", get("lowercase"), None),
    );
    args.form
        .insert("filename_sanitization", Value::Array(details));
    rupal_form::php::push(args.form, "#submit", Value::str(SETTINGS_SUBMIT));
}

fn settings_submit<'a>(
    _form: &'a mut PhpArray,
    state: &'a mut FormState,
    ctx: &'a FormContext,
) -> rupal_form::builder::HandlerFuture<'a> {
    Box::pin(async move {
        let env = ctx
            .services
            .downcast_ref::<ConfigFormEnv>()
            .ok_or_else(|| {
                rupal_form::FormError::Logic("settingsSubmit: no config services".into())
            })?;
        let value = state
            .get_value("filename_sanitization")
            .cloned()
            .unwrap_or(Value::Null);
        config_form::set_and_save(env, "file.settings", &[("filename_sanitization", value)]).await
    })
}

fn register(callbacks: &mut FormCallbacks) {
    callbacks.async_handler(SETTINGS_SUBMIT, settings_submit);
}

inventory::submit! {
    rupal_page::form::FormCallbacksRegistration {
        module: "file",
        register,
    }
}
