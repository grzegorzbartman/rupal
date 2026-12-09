//! The plugins of the `link` module equal the PHP plugin definitions
//! with provider `link` (`tests/fixtures/plugins.json`, made by `plugins.sh`
//! with Drush in the reference site).

// `allow-unwrap-in-tests` covers only `#[test]` functions, not helpers.
#![allow(clippy::unwrap_used)]

use rupal_entity::plugin::{Constraint, DisplayConfiguration, FieldFormatter, FieldType};
use rupal_entity::{FieldValue, RawItem};
use rupal_field::widget::FieldWidget;
use rupal_kernel::{CoreExtension, Kernel, RegistrySnapshot};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{PluginError, PluginType};
use serde_json::{Value as Json, json};

rupal_kernel::link_modules!(rupal_module_link);

fn fixture() -> Json {
    serde_json::from_str(include_str!("fixtures/plugins.json")).unwrap()
}

fn with_link() -> std::sync::Arc<RegistrySnapshot> {
    let kernel = Kernel::boot(CoreExtension::default()).unwrap();
    kernel.install(&["link"]).unwrap()
}

/// The definitions of `P` with provider `link`, as JSON objects like the fixture.
fn section<P: PluginType>(
    snapshot: &RegistrySnapshot,
    fields: impl Fn(&P::Definition) -> Json,
) -> Json {
    let mut out = serde_json::Map::new();
    for (id, def) in snapshot.plugins::<P>().definitions().unwrap().iter() {
        if def.provider.as_str() != "link" {
            continue;
        }
        let mut object = serde_json::Map::new();
        object.insert("provider".to_owned(), json!(def.provider.as_str()));
        if let Json::Object(rest) = fields(&def.definition) {
            object.extend(rest);
        }
        out.insert(id.to_string(), Json::Object(object));
    }
    Json::Object(out)
}

#[test]
fn plugin_definitions_equal_php() {
    let snapshot = with_link();
    let expected = fixture();
    let field_type = section::<FieldType>(&snapshot, |d| {
        json!({
            "label": d.label,
            "description": d.description,
            "category": d.category,
            "default_widget": d.default_widget,
            "default_formatter": d.default_formatter,
            "no_ui": d.no_ui,
        })
    });
    assert_eq!(field_type, expected["field_type"]);
    let widget = section::<FieldWidget>(&snapshot, |d| {
        json!({
            "label": d.label,
            "field_types": d.field_types,
            "multiple_values": d.multiple_values,
        })
    });
    assert_eq!(widget, expected["field_widget"]);
    let formatter = section::<FieldFormatter>(
        &snapshot,
        |d| json!({ "label": d.label, "field_types": d.field_types }),
    );
    assert_eq!(formatter, expected["field_formatter"]);
    let constraint = section::<Constraint>(&snapshot, |d| json!({ "label": d.label }));
    assert_eq!(constraint, expected["constraint"]);
}

#[test]
fn no_link_plugins_when_link_is_not_enabled() {
    let kernel = Kernel::boot(CoreExtension::default()).unwrap();
    let snapshot = kernel.snapshot();
    assert!(
        snapshot
            .plugins::<FieldFormatter>()
            .definitions()
            .unwrap()
            .is_empty()
    );
    assert!(matches!(
        snapshot
            .plugins::<FieldType>()
            .create_instance("link", RawItem::new()),
        Err(PluginError::NotFound { .. })
    ));
}

fn settings(pairs: &[(&str, Value)]) -> PhpArray {
    let mut array = PhpArray::new();
    for (key, value) in pairs {
        array.insert(*key, value.clone());
    }
    array
}

fn string(s: &str) -> Value {
    Value::String(s.as_bytes().to_vec())
}

#[test]
fn create_instances() {
    let snapshot = with_link();

    // Field type: an item from stored values.
    let mut raw = RawItem::new();
    raw.insert("uri".to_owned(), FieldValue::Str("internal:/".to_owned()));
    raw.insert("title".to_owned(), FieldValue::Null);
    raw.insert("options".to_owned(), FieldValue::Bytes(b"a:0:{}".to_vec()));
    let item = snapshot
        .plugins::<FieldType>()
        .create_instance("link", raw.clone())
        .unwrap();
    assert!(!item.is_empty());
    assert_eq!(item.to_raw(), raw);

    // Formatters: settings from config, defaults for missing keys.
    let formatters = snapshot.plugins::<FieldFormatter>();
    let config = DisplayConfiguration {
        settings: settings(&[("trim_length", Value::Int(30)), ("rel", string("nofollow"))]),
        ..DisplayConfiguration::default()
    };
    assert_eq!(
        formatters
            .create_instance("link", config.clone())
            .unwrap()
            .settings_summary(),
        ["Link text trimmed to 30 characters", "Add rel=\"nofollow\""]
    );
    assert_eq!(
        formatters
            .create_instance("link_separate", DisplayConfiguration::default())
            .unwrap()
            .settings_summary(),
        ["Link text trimmed to 80 characters"]
    );

    // Widget.
    let widget = snapshot
        .plugins::<FieldWidget>()
        .create_instance(
            "link_default",
            DisplayConfiguration {
                settings: settings(&[("placeholder_url", string("https://"))]),
                ..DisplayConfiguration::default()
            },
        )
        .unwrap();
    assert_eq!(widget.settings_summary(), ["URL placeholder: https://"]);

    // Constraints: message options, overridable as in Symfony.
    let constraints = snapshot.plugins::<Constraint>();
    let access = constraints
        .create_instance("LinkAccess", PhpArray::new())
        .unwrap();
    assert_eq!(
        access.messages(),
        [("message", "The URL '@uri' is inaccessible.")]
    );
    let custom = constraints
        .create_instance("LinkType", settings(&[("invalidMessage", string("Bad"))]))
        .unwrap();
    assert_eq!(custom.messages()[0], ("invalidMessage", "Bad"));
    assert!(matches!(
        constraints.create_instance("LinkType", settings(&[("nope", string("x"))])),
        Err(PluginError::Configuration { .. })
    ));
}
