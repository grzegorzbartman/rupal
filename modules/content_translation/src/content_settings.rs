//! content_translation on the content language settings page
//! (`ContentTranslationFormLanguageHooks`):
//! the alter of `language_content_settings_form` (the "Translatable"
//! checkbox of each bundle, the "Hide non translatable fields on
//! translation forms" checkbox, a checkbox per field whose translatability
//! is configurable and the "Translatable elements" of the fields with
//! column groups: `FieldSyncWidget`), its validation and its submit:
//! field translatability (`field.field.*` and new or changed
//! `core.base_field_override.*`), `ContentTranslationManager::setEnabled()`
//! and `setBundleTranslationSettings()` (the `content_translation` third
//! party settings of `language.content_settings.*`) and the
//! `translation_sync` third party settings of the fields.
//!
//! `installFieldStorageDefinitions()` when translation is enabled for the
//! first time on an entity type: `rupal_field::content_translation` (the
//! columns and indexes; no `entity.definitions.installed` rows).
//!
//! Not ported: the `contentTranslationDependentOptions` JavaScript of image
//! fields (the "File" element requires the others).

use rupal_form::builder::HandlerFuture;
use rupal_form::php::{self, t};
use rupal_form::{FormAlterArgs, FormContext, FormState};
use rupal_module_language::content_settings::{
    ContentLanguageSettingsForm, EntityTypeFacts, FieldFacts, FormLanguageContentSettingsFormAlter,
    visible_when_checked,
};
use rupal_php_compat::{PhpArray, Value};

/// The `#validate` handler name.
pub const VALIDATE: &str = "Drupal\\content_translation\\Hook\\ContentTranslationFormLanguageHooks::languageContentSettingsValidate";
/// The `#submit` handler name.
pub const SUBMIT: &str = "Drupal\\content_translation\\Hook\\ContentTranslationFormLanguageHooks::languageContentSettingsSubmit";

fn el(pairs: &[(&str, Value)]) -> Value {
    Value::Array(arr(pairs))
}

fn arr(pairs: &[(&str, Value)]) -> PhpArray {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    a
}

fn sub<'a>(a: &'a mut PhpArray, path: &[&str]) -> &'a mut PhpArray {
    let mut cur = a;
    for k in path {
        cur = php::arr_mut(cur, k);
    }
    cur
}

/// `ContentTranslationManager::isSupported()`.
fn is_supported(t: &EntityTypeFacts) -> bool {
    t.translatable && crate::SUPPORTED.iter().any(|(id, _)| *id == t.id)
}

/// The `content_translation` third party settings of stored content
/// language settings.
fn ct_settings(settings: Option<&PhpArray>) -> PhpArray {
    settings
        .map(|s| php::arr(&php::arr(s, "third_party_settings"), "content_translation"))
        .unwrap_or_default()
}

/// `isFieldTranslatabilityConfigurable()`, or a computed field.
fn shows_field(f: &FieldFacts) -> bool {
    let d = &f.def;
    d.computed
        || (d.storage.translatable
            && d.storage.provider != "content_translation"
            && !matches!(
                d.name.as_str(),
                "langcode" | "default_langcode" | "revision_translation_affected"
            ))
}

/// `FieldSyncWidget::widget()`: the "Translatable elements" checkboxes of a
/// field type with more than one column group.
fn sync_widget(f: &FieldFacts) -> Option<Value> {
    let groups = rupal_entity::field_type::field_type(&f.def.field_type)
        .map(|t| (t.column_groups)())
        .unwrap_or_default();
    if groups.len() < 2 {
        return None;
    }
    let mut options = PhpArray::new();
    let mut defaults = Vec::new();
    for (k, info) in groups.iter() {
        let key = php::key_str(k);
        let info = info.as_array().cloned().unwrap_or_default();
        options.insert(
            key.as_str(),
            t(&info.get("label").map(php::to_str).unwrap_or_default(), &[]),
        );
        if php::truthy(&info, "translatable") {
            defaults.push(key);
        }
    }
    let stored = f
        .config
        .as_ref()
        .map(|c| php::arr(&php::arr(c, "third_party_settings"), "content_translation"))
        .and_then(|ct| {
            ct.get("translation_sync")
                .and_then(Value::as_array)
                .cloned()
        });
    if let Some(stored) = stored {
        // The checkboxes' default value: the values that are option keys.
        defaults = stored
            .iter()
            .map(|(_, v)| php::to_str(v))
            .filter(|v| options.contains_key(v.as_str()))
            .collect();
    }
    Some(el(&[
        ("#type", Value::str("checkboxes")),
        ("#title", t("Translatable elements", &[])),
        ("#options", Value::Array(options)),
        ("#default_value", php::list(&defaults)),
    ]))
}

/// `ContentTranslationFormLanguageHooks::formLanguageContentSettingsFormAlter()`.
#[rupal_hook::hook(FormLanguageContentSettingsFormAlter)]
pub fn form_language_content_settings_form_alter(args: &mut FormAlterArgs<'_>) {
    let Some(form_object) = args.form_object::<ContentLanguageSettingsForm>() else {
        return;
    };
    if !form_object.administer_content_translation {
        return;
    }
    let form = &mut *args.form;
    // The entity types with translation enabled for a bundle are checked.
    let mut defaults: Vec<String> = php::arr(&php::arr(form, "entity_types"), "#default_value")
        .iter()
        .map(|(_, v)| php::to_str(v))
        .collect();
    for t in form_object.entity_types.iter() {
        let enabled = is_supported(t)
            && t.bundles
                .iter()
                .any(|b| php::truthy(&ct_settings(b.settings.as_ref()), "enabled"));
        if enabled && !defaults.contains(&t.id) {
            defaults.push(t.id.clone());
        }
    }
    let order: Vec<&str> = form_object
        .entity_types
        .iter()
        .map(|t| t.id.as_str())
        .filter(|id| defaults.iter().any(|d| d == id))
        .collect();
    sub(form, &["entity_types"]).insert("#default_value", php::list(&order));
    for et in form_object.entity_types.iter() {
        let supported = is_supported(et);
        for b in &et.bundles {
            sub(form, &["settings", &et.id, &b.id, "settings", "language"])
                .insert("#content_translation_skip_alter", Value::Bool(true));
            if !supported {
                sub(form, &["settings", &et.id]).insert(
                    "#title",
                    t(
                        "@label (Translation is not supported).",
                        &[("@label", Value::str(&et.label))],
                    ),
                );
                continue;
            }
            let ct = ct_settings(b.settings.as_ref());
            let bundle_settings = php::arr(&ct, "bundle_settings");
            let force_hidden = b.moderated;
            let mut hide = arr(&[
                ("#type", Value::str("checkbox")),
                (
                    "#title",
                    t("Hide non translatable fields on translation forms", &[]),
                ),
                (
                    "#default_value",
                    Value::Bool(
                        force_hidden || php::truthy(&bundle_settings, "untranslatable_fields_hide"),
                    ),
                ),
                ("#disabled", Value::Bool(force_hidden)),
                (
                    "#description",
                    if force_hidden {
                        t(
                            "Moderated content requires non-translatable fields to be edited in the original language form.",
                            &[],
                        )
                    } else {
                        Value::str("")
                    },
                ),
                (
                    "#states",
                    visible_when_checked(&format!("settings[{}][{}][translatable]", et.id, b.id)),
                ),
            ]);
            if !force_hidden {
                hide.remove("#disabled");
            }
            sub(
                form,
                &["settings", &et.id, &b.id, "settings", "content_translation"],
            )
            .insert("untranslatable_fields_hide", Value::Array(hide));
            let mut any_field = false;
            for f in &b.fields {
                if !shows_field(f) {
                    continue;
                }
                any_field = true;
                sub(form, &["settings", &et.id, &b.id, "fields"]).insert(
                    f.def.name.as_str(),
                    el(&[
                        (
                            "#label",
                            Value::str(f.def.label.as_deref().unwrap_or_default()),
                        ),
                        ("#type", Value::str("checkbox")),
                        ("#default_value", Value::Bool(f.def.translatable)),
                    ]),
                );
                if let Some(widget) = sync_widget(f) {
                    sub(form, &["settings", &et.id, &b.id, "columns"])
                        .insert(f.def.name.as_str(), widget);
                }
            }
            if any_field {
                sub(form, &["settings", &et.id, &b.id]).insert(
                    "translatable",
                    el(&[
                        ("#type", Value::str("checkbox")),
                        ("#default_value", Value::Bool(php::truthy(&ct, "enabled"))),
                    ]),
                );
            }
        }
    }
    php::push(form, "#validate", Value::str(VALIDATE));
    php::push(form, "#submit", Value::str(SUBMIT));
}

fn form_object(ctx: &FormContext) -> rupal_form::Result<ContentLanguageSettingsForm> {
    ctx.services
        .downcast_ref::<ContentLanguageSettingsForm>()
        .cloned()
        .ok_or_else(|| {
            rupal_form::FormError::Logic(
                "content_translation: no content language settings form".into(),
            )
        })
}

fn truthy(v: Option<&Value>) -> bool {
    v.is_some_and(|v| !rupal_render::markup::php_empty(v))
}

/// `languageContentSettingsValidate()`.
fn validate<'a>(
    form: &'a mut PhpArray,
    state: &'a mut FormState,
    ctx: &'a FormContext,
) -> HandlerFuture<'a> {
    Box::pin(async move {
        let settings = state
            .get_value("settings")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let locked: Vec<String> = ctx
            .services
            .downcast_ref::<ContentLanguageSettingsForm>()
            .map(|f| {
                f.languages
                    .iter()
                    .filter(|l| l.2)
                    .map(|l| l.1.clone())
                    .collect()
            })
            .unwrap_or_default();
        let locked_ids: Vec<String> = ctx
            .services
            .downcast_ref::<ContentLanguageSettingsForm>()
            .map(|f| {
                f.languages
                    .iter()
                    .filter(|l| l.2)
                    .map(|l| l.0.clone())
                    .collect()
            })
            .unwrap_or_default();
        for (tk, entity_settings) in settings.iter() {
            let entity_type = php::key_str(tk);
            let Some(entity_settings) = entity_settings.as_array() else {
                continue;
            };
            for (bk, bundle_settings) in entity_settings.iter() {
                let bundle = php::key_str(bk);
                let Some(bs) = bundle_settings.as_array() else {
                    continue;
                };
                if !truthy(bs.get("translatable")) {
                    continue;
                }
                let name = format!("settings][{entity_type}][{bundle}][translatable");
                let any = php::arr(bs, "fields")
                    .iter()
                    .any(|(_, v)| !rupal_render::markup::php_empty(v));
                if !any {
                    let label = form
                        .get("settings")
                        .and_then(|s| s.get(entity_type.as_str()))
                        .and_then(|s| s.get(bundle.as_str()))
                        .and_then(|s| s.get("settings"))
                        .and_then(|s| s.get("#label"))
                        .map(php::to_str)
                        .unwrap_or_default();
                    state.set_error_by_name(
                        &name,
                        t(
                            "At least one field needs to be translatable to enable %bundle for translation.",
                            &[("%bundle", Value::str(&label))],
                        ),
                    )?;
                }
                let language = php::arr(&php::arr(bs, "settings"), "language");
                let langcode = language
                    .get("langcode")
                    .map(php::to_str)
                    .unwrap_or_default();
                if !truthy(language.get("language_alterable")) && locked_ids.contains(&langcode) {
                    state.set_error_by_name(
                        &name,
                        t(
                            "Translation is not supported if language is always one of: @locked_languages",
                            &[("@locked_languages", Value::str(&locked.join(", ")))],
                        ),
                    )?;
                }
            }
        }
        Ok(())
    })
}

/// `FieldConfigBase::calculateDependencies()` for the module list: the
/// modules of the third party settings added or removed.
fn set_third_party_module(values: &mut PhpArray, module: &str, present: bool) {
    let mut deps = php::arr(values, "dependencies");
    let mut modules: Vec<String> = deps
        .get("module")
        .and_then(Value::as_array)
        .map(|a| a.iter().map(|(_, v)| php::to_str(v)).collect())
        .unwrap_or_default();
    modules.retain(|m| m != module);
    if present {
        modules.push(module.to_owned());
    }
    modules.sort();
    if modules.is_empty() {
        deps.remove("module");
    } else {
        deps.insert("module", php::list(&modules));
    }
    values.insert("dependencies", Value::Array(deps));
}

/// `BaseFieldDefinition::getConfig($bundle)` or the stored `FieldConfig`:
/// (config entity type, values, is new).
async fn field_config(
    form: &ContentLanguageSettingsForm,
    t: &EntityTypeFacts,
    bundle: &str,
    f: &FieldFacts,
) -> rupal_form::Result<(&'static str, PhpArray, bool)> {
    let db = |e: rupal_field::crud::CrudError| rupal_form::FormError::Database(e.to_string());
    if !f.def.storage.base_field {
        let name = format!("field.field.{}.{bundle}.{}", t.id, f.def.name);
        let data = rupal_field::crud::read_config(&form.conn, &name)
            .await
            .map_err(db)?
            .unwrap_or_default();
        return Ok(("field_config", data, false));
    }
    let name = format!("core.base_field_override.{}.{bundle}.{}", t.id, f.def.name);
    if let Some(data) = rupal_field::crud::read_config(&form.conn, &name)
        .await
        .map_err(db)?
    {
        return Ok(("base_field_override", data, false));
    }
    // BaseFieldOverride::createFromBaseFieldDefinition() and preSave():
    // the field settings of the field type, with the base field's values.
    let type_info = rupal_entity::field_type::field_type(&f.def.field_type);
    let mut settings = type_info.map(|i| (i.field_settings)()).unwrap_or_default();
    for (k, v) in f.def.settings.iter() {
        if settings.contains_key(k.clone()) {
            settings.insert(k.clone(), v.clone());
        }
    }
    let (kind, dep) = t.bundle_config_dependency(bundle);
    let mut deps = PhpArray::new();
    deps.insert(kind, php::list(&[dep.as_str()]));
    if let Some(provider) = type_info.map(|i| i.provider).filter(|p| *p != "core") {
        let mut modules = php::arr(&deps, "module")
            .iter()
            .map(|(_, v)| php::to_str(v))
            .collect::<Vec<_>>();
        modules.push(provider.to_owned());
        modules.sort();
        modules.dedup();
        deps.insert("module", php::list(&modules));
    }
    let values = arr(&[
        ("dependencies", Value::Array(deps)),
        (
            "id",
            Value::str(&format!("{}.{bundle}.{}", t.id, f.def.name)),
        ),
        ("field_name", Value::str(&f.def.name)),
        ("entity_type", Value::str(&t.id)),
        ("bundle", Value::str(bundle)),
        (
            "label",
            Value::str(f.def.label.as_deref().unwrap_or_default()),
        ),
        (
            "description",
            Value::str(f.def.description.as_deref().unwrap_or_default()),
        ),
        ("required", Value::Bool(f.def.required)),
        ("translatable", Value::Bool(f.def.translatable)),
        ("default_value", Value::Array(f.def.default_value.clone())),
        (
            "default_value_callback",
            Value::str(f.def.default_value_callback.as_deref().unwrap_or_default()),
        ),
        ("settings", Value::Array(settings)),
        ("field_type", Value::str(&f.def.field_type)),
    ]);
    Ok(("base_field_override", values, true))
}

async fn save_field_config(
    form: &ContentLanguageSettingsForm,
    kind: &str,
    values: PhpArray,
    is_new: bool,
) -> rupal_form::Result<()> {
    let langcode = if is_new {
        form.langcode.clone()
    } else {
        values
            .get("langcode")
            .map_or_else(|| form.langcode.clone(), php::to_str)
    };
    rupal_field::crud::save_config_entity(&form.conn, kind, values, &langcode, is_new)
        .await
        .map_err(|e| rupal_form::FormError::Database(e.to_string()))?;
    Ok(())
}

/// `languageContentSettingsSubmit()`.
fn submit<'a>(
    _form: &'a mut PhpArray,
    state: &'a mut FormState,
    ctx: &'a FormContext,
) -> HandlerFuture<'a> {
    Box::pin(async move {
        let form = form_object(ctx)?;
        let entity_types = state
            .get_value("entity_types")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let settings = state
            .get_value("settings")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        for (tk, entity_settings) in settings.iter() {
            let entity_type = php::key_str(tk);
            let Some(t) = form.entity_type(&entity_type).cloned() else {
                continue;
            };
            let Some(entity_settings) = entity_settings.as_array() else {
                continue;
            };
            let type_checked = truthy(entity_types.get(entity_type.as_str()));
            for (bk, bundle_settings) in entity_settings.iter() {
                let bundle = php::key_str(bk);
                let Some(bs) = bundle_settings.as_array() else {
                    continue;
                };
                let Some(b) = t.bundle(&bundle) else {
                    continue;
                };
                let has_translatable = bs.contains_key("translatable");
                let bundle_translatable = truthy(bs.get("translatable")) && type_checked;
                let columns = php::arr(bs, "columns");
                let (stored, _) = form.load_settings(&entity_type, &bundle).await?;
                let enabled_before = php::truthy(&ct_settings(Some(&stored)), "enabled");
                for (fk, value) in php::arr(bs, "fields").iter() {
                    let field_name = php::key_str(fk);
                    let mut translatable = truthy(Some(value)) && bundle_translatable;
                    if let Some(c) = columns.get(field_name.as_str()).and_then(Value::as_array)
                        && !c.iter().any(|(_, v)| !rupal_render::markup::php_empty(v))
                    {
                        translatable = false;
                    }
                    if !bundle_translatable && !enabled_before {
                        continue;
                    }
                    let Some(f) = b.fields.iter().find(|f| f.def.name == field_name) else {
                        continue;
                    };
                    let (kind, mut values, is_new) = field_config(&form, &t, &bundle, f).await?;
                    if php::truthy(&values, "translatable") != translatable {
                        values.insert("translatable", Value::Bool(translatable));
                        save_field_config(&form, kind, values, is_new).await?;
                    }
                }
                if !has_translatable {
                    continue;
                }
                // setEnabled(), setBundleTranslationSettings().
                for step in 0..2 {
                    let (mut values, is_new) = form.load_settings(&entity_type, &bundle).await?;
                    let mut third = php::arr(&values, "third_party_settings");
                    let mut ct = php::arr(&third, "content_translation");
                    if step == 0 {
                        ct.insert("enabled", Value::Bool(bundle_translatable));
                    } else {
                        // The schema: a sequence of strings ('1', '0').
                        let mut bundle_settings = PhpArray::new();
                        for (k, v) in
                            php::arr(&php::arr(bs, "settings"), "content_translation").iter()
                        {
                            bundle_settings.insert(k.clone(), Value::str(&php_string(v)));
                        }
                        ct.insert("bundle_settings", Value::Array(bundle_settings));
                    }
                    third.insert("content_translation", Value::Array(ct));
                    values.insert("third_party_settings", Value::Array(third));
                    form.save_settings(&entity_type, &bundle, values, is_new)
                        .await?;
                }
                // ContentTranslationHooks::languageContentSettingsUpdate().
                if bundle_translatable && !enabled_before {
                    rupal_field::content_translation::install_field_storage_definitions(
                        &form.conn,
                        &entity_type,
                    )
                    .await
                    .map_err(|e| rupal_form::FormError::Database(e.to_string()))?;
                }
                // translation_sync.
                for (fk, column_settings) in columns.iter() {
                    let field_name = php::key_str(fk);
                    let Some(f) = b.fields.iter().find(|f| f.def.name == field_name) else {
                        continue;
                    };
                    let (kind, mut values, is_new) = field_config(&form, &t, &bundle, f).await?;
                    let mut third = php::arr(&values, "third_party_settings");
                    if php::truthy(&values, "translatable") {
                        let mut ct = php::arr(&third, "content_translation");
                        ct.insert("translation_sync", column_settings.clone());
                        third.insert("content_translation", Value::Array(ct));
                    } else if let Some(Value::Array(mut ct)) =
                        third.get("content_translation").cloned()
                    {
                        ct.remove("translation_sync");
                        if ct.is_empty() {
                            third.remove("content_translation");
                        } else {
                            third.insert("content_translation", Value::Array(ct));
                        }
                    }
                    let present = third.contains_key("content_translation");
                    if third.is_empty() {
                        values.remove("third_party_settings");
                    } else {
                        values.insert("third_party_settings", Value::Array(third));
                    }
                    set_third_party_module(&mut values, "content_translation", present);
                    save_field_config(&form, kind, values, is_new).await?;
                }
            }
        }
        // The field definitions and the bundle info of the next request.
        rupal_field::crud::invalidate(
            &form.conn,
            &["entity_bundles", "entity_field_info", "views_data"],
        )
        .await
        .map_err(|e| rupal_form::FormError::Database(e.to_string()))?;
        Ok(())
    })
}

/// A checkbox value as PHP's string cast for a string schema (`TRUE` is
/// `'1'`; an unchecked box is `0`).
fn php_string(v: &Value) -> String {
    match v {
        Value::Bool(true) => "1".into(),
        Value::Bool(false) => "0".into(),
        v => php::to_str(v),
    }
}

fn register(callbacks: &mut rupal_form::FormCallbacks) {
    callbacks.async_handler(VALIDATE, validate);
    callbacks.async_handler(SUBMIT, submit);
}

inventory::submit! {
    rupal_page::form::FormCallbacksRegistration {
        module: "content_translation",
        register,
    }
}
