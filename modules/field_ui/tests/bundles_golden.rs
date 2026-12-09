//! Golden test of the Field UI of the user, block_content and taxonomy_term
//! bundles: the config rows PHP wrote in
//! `parity/journeys/field-ui-bundles/journey.py` (serialized, UUIDs masked;
//! `tests/fixtures/bundles/<step>.json`) against what the bundle display
//! specs and `rupal_field::crud` compute, without a database. The live
//! journey compares every step's rows on the scratch sites.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;

use rupal_config::entity::{ConfigEntity, core_config_entity_type};
use rupal_config::schema::{SchemaRegistry, cast_config};
use rupal_field::crud::{self, DisplayContext, EntityDisplay};
use rupal_module_field_ui::Target;
use rupal_php_compat::{PhpArray, Value, serialize, unserialize};

fn fixture(step: &str) -> BTreeMap<String, String> {
    let text = match step {
        "baseline" => include_str!("fixtures/bundles/baseline.json"),
        "u-text" => include_str!("fixtures/bundles/u-text.json"),
        "b-text" => include_str!("fixtures/bundles/b-text.json"),
        "t-text" => include_str!("fixtures/bundles/t-text.json"),
        "u-mode-on" => include_str!("fixtures/bundles/u-mode-on.json"),
        "t-reuse" => include_str!("fixtures/bundles/t-reuse.json"),
        other => panic!("no fixture {other}"),
    };
    serde_json::from_str(text).unwrap()
}

/// A row of the fixture (the journey masks the UUID as `s:36:"UUID"`; the
/// test masks it as the valid `s:4:"UUID"`).
fn row(step: &str, name: &str) -> String {
    fixture(step)
        .remove(name)
        .unwrap_or_else(|| panic!("{step}: no row {name}"))
        .replace("s:36:\"UUID\"", "s:4:\"UUID\"")
}

/// A stored row as values (the PHP row of the fixture, UUID masked).
fn values(step: &str, name: &str) -> PhpArray {
    match unserialize(row(step, name).as_bytes()).unwrap() {
        Value::Array(a) => a,
        other => panic!("{name}: {other:?}"),
    }
}

fn schema() -> SchemaRegistry {
    SchemaRegistry::declared_all(&[])
}

/// What `ConfigEntityStorage::save()` stores for the values: the third
/// party dependencies, `toArray()` and the schema cast of `Config::save()`,
/// serialized, UUID masked.
fn stored(type_id: &str, name: &str, values: PhpArray, is_new: bool) -> String {
    let t = core_config_entity_type(type_id).unwrap();
    let mut entity = if is_new {
        ConfigEntity::create(&t, values, "en")
    } else {
        ConfigEntity::from_values(&t, values)
    };
    let mut values = entity.values().clone();
    values.insert("uuid", Value::str("UUID"));
    entity = ConfigEntity::from_values(&t, values);
    // ConfigEntityStorage::save(): the third party settings' providers.
    entity.add_third_party_dependencies(&t);
    let array = entity.to_array(&t).unwrap();
    let cast = cast_config(&schema(), name, &Value::Array(array)).unwrap();
    String::from_utf8(serialize(&cast)).unwrap()
}

fn display_name(context: DisplayContext, target: &Target, mode: &str) -> String {
    format!(
        "{}{}.{}.{mode}",
        context.prefix(),
        target.entity_type,
        target.bundle
    )
}

/// The display of a mode after a new field: `EntityDisplayRebuilder` saved
/// it with the field hidden; the default mode then shows the field
/// (`configureEntityFormDisplay()`/`configureEntityViewDisplay()`).
fn display_after_add(
    target: &Target,
    context: DisplayContext,
    mode: &str,
    fields: &[(&str, &str)],
    new_field: &str,
) -> String {
    let fields: Vec<(String, String)> = fields
        .iter()
        .map(|(n, t)| ((*n).to_owned(), (*t).to_owned()))
        .collect();
    let name = display_name(context, target, mode);
    let stored_before = fixture("baseline")
        .contains_key(&name)
        .then(|| values("baseline", &name));
    let is_new = stored_before.is_none();
    let spec = target.display_spec(context, mode, fields, "en", true);
    let mut display = EntityDisplay::from_values(spec, stored_before);
    if mode == "default" {
        display.set_component(new_field, PhpArray::new());
    }
    let values = display.to_config();
    let type_id = match context {
        DisplayContext::Form => "entity_form_display",
        DisplayContext::View => "entity_view_display",
    };
    stored(type_id, &name, values, is_new)
}

#[test]
fn user_field_add_matches_php() {
    let target = Target::new("user", "user").unwrap();
    let fields = [("user_picture", "image"), ("field_fuu_text", "string")];
    for (context, mode) in [
        (DisplayContext::Form, "default"),
        (DisplayContext::View, "default"),
        (DisplayContext::View, "compact"),
    ] {
        let name = display_name(context, &target, mode);
        assert_eq!(
            display_after_add(&target, context, mode, &fields, "field_fuu_text"),
            row("u-text", &name),
            "{name}"
        );
    }
    // FieldStorageConfig and FieldConfig: the module dependency of a type
    // without bundle entities.
    let storage =
        crud::new_field_storage("user", "field_fuu_text", "string", &PhpArray::new(), 1).unwrap();
    assert_eq!(
        stored(
            "field_storage_config",
            "field.storage.user.field_fuu_text",
            storage,
            true
        ),
        row("u-text", "field.storage.user.field_fuu_text")
    );
    let field = crud::new_field(
        "user",
        "user",
        "field_fuu_text",
        "string",
        "FU Text",
        &target.bundle_dependency(),
    )
    .unwrap();
    assert_eq!(
        stored(
            "field_config",
            "field.field.user.user.field_fuu_text",
            field,
            true
        ),
        row("u-text", "field.field.user.user.field_fuu_text")
    );
}

#[test]
fn block_content_field_add_matches_php() {
    let target = Target::new("block_content", "basic").unwrap();
    let fields = [("body", "text_long"), ("field_fub_text", "string")];
    for context in [DisplayContext::Form, DisplayContext::View] {
        let name = display_name(context, &target, "default");
        assert_eq!(
            display_after_add(&target, context, "default", &fields, "field_fub_text"),
            row("b-text", &name),
            "{name}"
        );
    }
    let field = crud::new_field(
        "block_content",
        "basic",
        "field_fub_text",
        "string",
        "FU Text",
        &target.bundle_dependency(),
    )
    .unwrap();
    assert_eq!(
        stored(
            "field_config",
            "field.field.block_content.basic.field_fub_text",
            field,
            true
        ),
        row("b-text", "field.field.block_content.basic.field_fub_text")
    );
}

#[test]
fn taxonomy_term_field_add_creates_php_displays() {
    // Drupal 12's vocabularies have no displays until a field is added:
    // the new displays carry the base fields' configurable components.
    let target = Target::new("taxonomy_term", "fu_tags").unwrap();
    let fields = [("field_fut_text", "string")];
    for context in [DisplayContext::Form, DisplayContext::View] {
        let name = display_name(context, &target, "default");
        assert_eq!(
            display_after_add(&target, context, "default", &fields, "field_fut_text"),
            row("t-text", &name),
            "{name}"
        );
    }
}

#[test]
fn copy_of_the_default_view_display_matches_php() {
    // EntityViewDisplayStatusController::toggleStatus() of a mode without
    // a display: LayoutBuilderEntityViewDisplay::createCopy() of default.
    let target = Target::new("user", "user").unwrap();
    let fields: Vec<(String, String)> = [
        ("user_picture", "image"),
        ("field_fuu_text", "string"),
        ("field_fuu_int", "integer"),
    ]
    .iter()
    .map(|(n, t)| ((*n).to_owned(), (*t).to_owned()))
    .collect();
    let spec = |m: &str| target.display_spec(DisplayContext::View, m, fields.clone(), "en", true);
    let default = EntityDisplay::from_values(
        spec("default"),
        Some(values(
            "u-mode-on",
            "core.entity_view_display.user.user.default",
        )),
    );
    let mut copy = default.create_copy(spec("full"));
    rupal_module_field_ui::modes::reset_layout_builder(&mut copy);
    copy.set_status(true);
    let name = "core.entity_view_display.user.user.full";
    let ours = stored("entity_view_display", name, copy.to_config(), true);
    let php = row("u-mode-on", name);
    let at = ours
        .bytes()
        .zip(php.bytes())
        .position(|(a, b)| a != b)
        .unwrap_or(0);
    assert_eq!(
        ours,
        php,
        "first difference at {at}: {}",
        &ours[at.saturating_sub(80)..]
    );
}

#[test]
fn bundle_labels_and_dependencies() {
    let user = Target::new("user", "user").unwrap();
    assert_eq!(
        user.bundle_dependency(),
        crud::BundleDependency::Module("user".into())
    );
    assert_eq!(user.source_label(), "entity type");
    let term = Target::new("taxonomy_term", "tags").unwrap();
    assert_eq!(
        term.bundle_dependency(),
        crud::BundleDependency::Config("taxonomy.vocabulary.tags".into())
    );
    assert_eq!(
        term.base_path,
        "admin/structure/taxonomy/manage/tags/overview"
    );
    assert!(Target::new("comment", "comment").is_none());
}
