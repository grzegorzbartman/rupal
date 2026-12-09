//! Golden test of the values the Field UI journey saves: the config
//! rows PHP wrote after each step of `parity/journeys/field_ui/journey.py`
//! (`tests/fixtures/journey_php.json`, UUIDs masked) against what
//! `rupal_field::crud` and the node display specs compute, without a
//! database. The live journey compares the same rows on the reference site.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use rupal_field::crud::{self, DisplayContext, EntityDisplay};
use rupal_module_node::node_type::display_spec;
use rupal_php_compat::{PhpArray, Value};
use serde_json::{Map, Value as Json};

fn fixture() -> Json {
    serde_json::from_str(include_str!("fixtures/journey_php.json")).unwrap()
}

/// A PHP value as the fixture's JSON (arrays are objects with string keys).
fn to_json(v: &Value) -> Json {
    match v {
        Value::Null => Json::Null,
        Value::Bool(b) => Json::Bool(*b),
        Value::Int(i) => Json::from(*i),
        Value::Float(f) => Json::from(*f),
        Value::String(s) => Json::String(String::from_utf8_lossy(s).into_owned()),
        Value::Array(a) => {
            let mut m = Map::new();
            for (k, x) in a.iter() {
                m.insert(
                    String::from_utf8_lossy(&k.to_php_string()).into_owned(),
                    to_json(x),
                );
            }
            Json::Object(m)
        }
        _ => Json::Null,
    }
}

fn from_json(v: &Json) -> Value {
    match v {
        Json::Null => Value::Null,
        Json::Bool(b) => Value::Bool(*b),
        Json::Number(n) => n
            .as_i64()
            .map_or_else(|| Value::Float(n.as_f64().unwrap()), Value::Int),
        Json::String(s) => Value::str(s),
        Json::Array(_) => unreachable!(),
        Json::Object(m) => {
            let mut a = PhpArray::new();
            for (k, x) in m {
                match k.parse::<i64>() {
                    Ok(i) => a.insert(i, from_json(x)),
                    Err(_) => a.insert(k.as_str(), from_json(x)),
                };
            }
            Value::Array(a)
        }
    }
}

/// The values plus the `ConfigEntity::create()` defaults, UUID masked.
fn with_defaults(mut values: PhpArray) -> Json {
    values.insert("uuid", Value::str("UUID"));
    values.insert("langcode", Value::str("en"));
    values.insert("status", Value::Bool(true));
    to_json(&Value::Array(values))
}

fn config(step: &str, name: &str) -> Json {
    fixture()["steps"][step]["config"][name].clone()
}

#[test]
fn field_storage_and_field_values_equal_php() {
    let mut settings = PhpArray::new();
    settings.insert("max_length", Value::str("255"));
    let text = crud::new_field_storage("node", "field_rj_text", "string", &settings, 1).unwrap();
    assert_eq!(
        with_defaults(text.clone()),
        config("int", "field.storage.node.field_rj_text")
    );
    let int =
        crud::new_field_storage("node", "field_rj_int", "integer", &PhpArray::new(), 1).unwrap();
    assert_eq!(
        with_defaults(int.clone()),
        config("int", "field.storage.node.field_rj_int")
    );

    let field = crud::new_field(
        "node",
        "rjourney",
        "field_rj_text",
        "string",
        "RJ Text",
        &"node.type.rjourney".into(),
    )
    .unwrap();
    assert_eq!(
        with_defaults(field),
        config("int", "field.field.node.rjourney.field_rj_text")
    );
    let field = crud::new_field(
        "node",
        "rjourney",
        "field_rj_int",
        "integer",
        "RJ Int",
        &"node.type.rjourney".into(),
    )
    .unwrap();
    assert_eq!(
        with_defaults(field),
        config("int", "field.field.node.rjourney.field_rj_int")
    );

    // entity.storage_schema.sql rows PHP writes (Rupal does not write them;
    // the arrays are equal).
    for (storage, name) in [(text, "field_rj_text"), (int, "field_rj_int")] {
        let mut with_uuid = storage.clone();
        with_uuid.insert("uuid", Value::str("x"));
        let rows = crud::storage_schema_rows(&with_uuid).unwrap();
        let mut got = PhpArray::new();
        for (t, schema) in rows {
            got.insert(t.as_str(), Value::Array(schema));
        }
        assert_eq!(
            to_json(&Value::Array(got)),
            fixture()["steps"]["int"]["storage_schema"][format!("node.field_schema_data.{name}")]
        );
    }
}

fn display(
    context: DisplayContext,
    stored: Option<&Json>,
    fields: &[(&str, &str)],
) -> EntityDisplay {
    let fields = fields
        .iter()
        .map(|(n, t)| ((*n).to_owned(), (*t).to_owned()))
        .collect();
    let spec = display_spec(context, "rjourney", "default", fields, "en");
    let stored = stored.map(|j| match from_json(j) {
        Value::Array(a) => a,
        _ => unreachable!(),
    });
    EntityDisplay::from_values(spec, stored)
}

fn compare(d: &mut EntityDisplay, step: &str, name: &str) {
    let got = to_json(&Value::Array(d.to_config()));
    let want = config(step, name);
    for key in [
        "content",
        "hidden",
        "dependencies",
        "id",
        "bundle",
        "mode",
        "targetEntityType",
    ] {
        assert_eq!(got[key], want[key], "{step} {name} {key}");
    }
}

#[test]
fn displays_equal_php_after_each_step() {
    let form = "core.entity_form_display.node.rjourney.default";
    let view = "core.entity_view_display.node.rjourney.default";
    let text = [("field_rj_text", "string")];
    let both = [("field_rj_text", "string"), ("field_rj_int", "integer")];
    // text: new displays with the first field.
    for (ctx, name) in [(DisplayContext::Form, form), (DisplayContext::View, view)] {
        let mut d = display(ctx, None, &text);
        d.set_component("field_rj_text", PhpArray::new());
        compare(&mut d, "text", name);
    }
    // int: the stored displays get the second field.
    for (ctx, name) in [(DisplayContext::Form, form), (DisplayContext::View, view)] {
        let stored = config("text", name);
        let mut d = display(ctx, Some(&stored), &both);
        d.set_component("field_rj_int", PhpArray::new());
        compare(&mut d, "int", name);
    }
    // form: the weights of the two fields swapped.
    let stored = config("int", form);
    let mut d = display(DisplayContext::Form, Some(&stored), &both);
    for (field, weight) in [("field_rj_text", 122), ("field_rj_int", 121)] {
        let mut options = d.component(field).unwrap().clone();
        options.insert("weight", Value::Int(weight));
        d.set_component(field, options);
    }
    compare(&mut d, "form", form);
    // display: another formatter and an inline label.
    let stored = config("form", view);
    let mut d = display(DisplayContext::View, Some(&stored), &both);
    let mut options = d.component("field_rj_int").unwrap().clone();
    options.insert("type", Value::str("number_unformatted"));
    options.insert("label", Value::str("inline"));
    d.set_component("field_rj_int", options);
    compare(&mut d, "display", view);
    // deltext: the deleted field leaves both displays.
    for (ctx, name) in [(DisplayContext::Form, form), (DisplayContext::View, view)] {
        let stored = config("display", name);
        let mut d = display(ctx, Some(&stored), &[("field_rj_int", "integer")]);
        d.forget("field_rj_text");
        compare(&mut d, "deltext", name);
    }
}
