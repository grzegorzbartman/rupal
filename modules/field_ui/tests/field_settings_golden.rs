//! Golden test of the field settings of the Field UI field types: the `field.storage.*` and `field.field.*` rows
//! that PHP wrote in the journey steps `x-*` of
//! `parity/journeys/field-ui-bundles/journey.py` (state after `x-image`,
//! `tests/fixtures/bundles/x-image.json`, serialized, UUIDs masked) against
//! what `field_settings` (validation, `storageSettingsToConfigData()`) and
//! `rupal_field::crud` (defaults, dependencies) compute from the same
//! submitted values, without a database. The live journey compares the rows
//! of every step on the scratch sites.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;

use rupal_config::entity::{ConfigEntity, core_config_entity_type};
use rupal_config::schema::{SchemaRegistry, cast_config};
use rupal_field::crud;
use rupal_module_field_ui::Target;
use rupal_module_field_ui::field_settings;
use rupal_php_compat::{PhpArray, Value, serialize};

// The config schema of `entity_reference_selection.default:user` (the user
// module's declarations; a crate the test never names is not linked).
use rupal_module_user as _;

fn row(name: &str) -> String {
    let rows: BTreeMap<String, String> =
        serde_json::from_str(include_str!("fixtures/bundles/x-image.json")).unwrap();
    rows.get(name)
        .unwrap_or_else(|| panic!("no row {name}"))
        .replace("s:36:\"UUID\"", "s:4:\"UUID\"")
}

/// What `ConfigEntityStorage::save()` stores (see `bundles_golden.rs`).
fn stored(type_id: &str, name: &str, values: PhpArray) -> String {
    let t = core_config_entity_type(type_id).unwrap();
    let entity = ConfigEntity::create(&t, values, "en");
    let mut values = entity.values().clone();
    values.insert("uuid", Value::str("UUID"));
    let entity = ConfigEntity::from_values(&t, values);
    let array = entity.to_array(&t).unwrap();
    let cast = cast_config(
        &SchemaRegistry::declared_all(&[]),
        name,
        &Value::Array(array),
    )
    .unwrap();
    String::from_utf8(serialize(&cast)).unwrap()
}

fn arr(pairs: &[(&str, Value)]) -> PhpArray {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    a
}

fn storage(name: &str, type_id: &str, settings: &PhpArray, cardinality: i64) -> String {
    let mut values = crud::new_field_storage("node", name, type_id, settings, cardinality).unwrap();
    // The array settings the field UI keeps after the merge.
    for key in ["allowed_values", "default_image"] {
        if let Some(v) = settings.get(key) {
            match values.get_mut("settings") {
                Some(Value::Array(s)) => s.insert(key, v.clone()),
                _ => panic!("settings"),
            };
        }
    }
    stored(
        "field_storage_config",
        &format!("field.storage.node.{name}"),
        values,
    )
}

fn field(name: &str, type_id: &str, label: &str, settings: PhpArray, target: &str) -> String {
    let t = Target::new("node", "fu_page").unwrap();
    let mut values = crud::new_field(
        "node",
        "fu_page",
        name,
        type_id,
        label,
        &t.bundle_dependency(),
    )
    .unwrap();
    let mut merged = crud::field_settings(type_id, &settings);
    for key in ["handler_settings", "default_image"] {
        if let Some(v) = settings.get(key) {
            merged.insert(key, v.clone());
        }
    }
    values.insert(
        "dependencies",
        Value::Array(crud::field_dependencies(
            "node",
            name,
            type_id,
            &t.bundle_dependency(),
            target,
            &merged,
        )),
    );
    values.insert("settings", Value::Array(merged));
    stored(
        "field_config",
        &format!("field.field.node.fu_page.{name}"),
        values,
    )
}

fn rows(r: &[(&str, &str)]) -> Vec<(String, String, i64)> {
    r.iter()
        .map(|(k, l)| ((*k).to_owned(), (*l).to_owned(), 0))
        .collect()
}

#[test]
fn list_storages_equal_php() {
    // `x-list-edit`: the first value removed, the second renamed.
    let values =
        field_settings::validate_allowed_values("list_string", &rows(&[("b", "Beta 2")]), false)
            .unwrap();
    let settings = arr(&[(
        "allowed_values",
        field_settings::allowed_values_config("list_string", &values),
    )]);
    assert_eq!(
        storage("field_fux_list", "list_string", &settings, 1),
        row("field.storage.node.field_fux_list")
    );
    let values =
        field_settings::validate_allowed_values("list_integer", &rows(&[("1", "One")]), false)
            .unwrap();
    let settings = arr(&[(
        "allowed_values",
        field_settings::allowed_values_config("list_integer", &values),
    )]);
    assert_eq!(
        storage("field_fux_lint", "list_integer", &settings, 1),
        row("field.storage.node.field_fux_lint")
    );
    // `x-lint`: PHP's message for a key that is not an integer.
    let err =
        field_settings::validate_allowed_values("list_integer", &rows(&[("x", "One")]), false)
            .unwrap_err();
    assert_eq!(
        rupal_form::php::to_str(&err),
        "Allowed values list: keys must be integers."
    );
}

#[test]
fn reference_fields_equal_php() {
    let target = |t: &str| arr(&[("target_type", Value::str(t))]);
    assert_eq!(
        storage(
            "field_fux_tags",
            "entity_reference",
            &target("taxonomy_term"),
            -1
        ),
        row("field.storage.node.field_fux_tags")
    );
    assert_eq!(
        storage("field_fux_user", "entity_reference", &target("user"), 1),
        row("field.storage.node.field_fux_user")
    );
    let bundles = |b: &[&str]| {
        let mut a = PhpArray::new();
        for x in b {
            a.insert(*x, Value::str(x));
        }
        Value::Array(a)
    };
    // `x-tags-edit`: two vocabularies, auto-create.
    let tags = arr(&[
        ("handler", Value::str("default:taxonomy_term")),
        (
            "handler_settings",
            Value::Array(arr(&[
                ("target_bundles", bundles(&["fu_tags", "fu_second"])),
                (
                    "sort",
                    Value::Array(arr(&[
                        ("field", Value::str("name")),
                        ("direction", Value::str("asc")),
                    ])),
                ),
                ("auto_create", Value::Bool(true)),
                ("auto_create_bundle", Value::str("")),
            ])),
        ),
    ]);
    assert_eq!(
        field(
            "field_fux_tags",
            "entity_reference",
            "FU Tags",
            tags,
            "taxonomy_term"
        ),
        row("field.field.node.fu_page.field_fux_tags")
    );
    // `x-user`: anonymous excluded, no filter, all bundles (NULL).
    let user = arr(&[
        ("handler", Value::str("default:user")),
        (
            "handler_settings",
            Value::Array(arr(&[
                ("include_anonymous", Value::Bool(false)),
                (
                    "filter",
                    Value::Array(arr(&[("type", Value::str("_none"))])),
                ),
                ("target_bundles", Value::Null),
                (
                    "sort",
                    Value::Array(arr(&[
                        ("field", Value::str("_none")),
                        ("direction", Value::str("ASC")),
                    ])),
                ),
                ("auto_create", Value::Bool(false)),
            ])),
        ),
    ]);
    assert_eq!(
        field(
            "field_fux_user",
            "entity_reference",
            "FU User",
            user,
            "user"
        ),
        row("field.field.node.fu_page.field_fux_user")
    );
}

#[test]
fn file_and_image_fields_equal_php() {
    // `x-file`: "TXT, pdf", "/docs/", "2 MB", description on.
    let extensions = field_settings::validate_extensions("TXT, pdf", false).unwrap();
    assert!(field_settings::valid_bytes("2 MB"));
    let file = arr(&[
        ("handler", Value::str("default:file")),
        ("file_directory", Value::str("docs")),
        ("file_extensions", Value::str(&extensions)),
        ("max_filesize", Value::str("2 MB")),
        ("description_field", Value::str("1")),
    ]);
    assert_eq!(
        field("field_fux_file", "file", "FU File", file, "file"),
        row("field.field.node.fu_page.field_fux_file")
    );
    assert_eq!(
        storage(
            "field_fux_file",
            "file",
            &arr(&[("display_field", Value::str("1"))]),
            1
        ),
        row("field.storage.node.field_fux_file")
    );
    // `x-image`: the form posts the default image without a file (`uuid`
    // `''`).
    let default_image = Value::Array(arr(&[
        ("uuid", Value::str("")),
        ("alt", Value::str("")),
        ("title", Value::str("")),
        ("width", Value::Null),
        ("height", Value::Null),
    ]));
    assert_eq!(
        storage(
            "field_fux_image",
            "image",
            &arr(&[("default_image", default_image.clone())]),
            1
        ),
        row("field.storage.node.field_fux_image")
    );
    let image = arr(&[
        ("handler", Value::str("default:file")),
        ("min_resolution", Value::str("10x20")),
        ("alt_field_required", Value::str("0")),
        ("title_field", Value::str("1")),
        ("default_image", default_image),
    ]);
    assert_eq!(
        field("field_fux_image", "image", "FU Image", image, "file"),
        row("field.field.node.fu_page.field_fux_image")
    );
}
