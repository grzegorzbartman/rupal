//! Parity of content entity type definitions, base field definitions and
//! the table mapping with PHP Drupal 12.0.0-rc1
//! (`tests/fixtures/definitions.json`, made by `tests/fixtures/definitions.sh`).

// Test helpers unwrap fixture data.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use rupal_entity::base_field::{BaseFieldDefinition, FieldStorage};
use rupal_entity::entity_type::{EntityTypeDefinition, entity_type, entity_types};
use rupal_entity::table_mapping::TableMapping;
use rupal_php_compat::{PhpArray, Value};
use rupal_typed_data::DataDefinition;
use rupal_typed_data::php::{from_json, to_json};
use serde_json::{Value as J, json};

fn fixture() -> J {
    serde_json::from_str(include_str!("fixtures/definitions.json")).unwrap()
}

/// Order-sensitive JSON text; `{}` and `[]` are the same empty PHP array.
fn text(v: &J) -> String {
    fn norm(v: &J) -> J {
        match v {
            J::Object(m) if m.is_empty() => J::Array(Vec::new()),
            J::Object(m) => J::Object(m.iter().map(|(k, v)| (k.clone(), norm(v))).collect()),
            J::Array(a) => J::Array(a.iter().map(norm).collect()),
            other => other.clone(),
        }
    }
    serde_json::to_string(&norm(v)).unwrap()
}

fn php(a: &PhpArray) -> J {
    to_json(&Value::Array(a.clone()))
}

fn pairs(p: &[(&str, &str)]) -> J {
    J::Object(p.iter().map(|(k, v)| ((*k).to_owned(), json!(v))).collect())
}

fn diff(errors: &mut Vec<String>, what: String, rust: &J, php: &J) {
    if text(rust) != text(php) {
        errors.push(format!(
            "{what}\n   rust: {}\n   php:  {}",
            text(rust),
            text(php)
        ));
    }
}

fn properties(defs: &[(String, DataDefinition)]) -> J {
    J::Array(
        defs.iter()
            .map(|(name, d)| {
                json!({
                    "name": name,
                    "type": d.data_type,
                    "label": d.label,
                    "required": d.required,
                    "computed": d.computed,
                    "read_only": d.read_only,
                    "internal": d.internal,
                    "constraints": php(&d.get_constraints()),
                    "settings": php(&d.settings),
                })
            })
            .collect(),
    )
}

fn base_field_json(f: &BaseFieldDefinition) -> J {
    json!({
        "name": f.name,
        "type": f.field_type,
        "label": f.label,
        "description": f.description,
        "provider": f.provider,
        "cardinality": f.cardinality,
        "required": f.required,
        "translatable": f.translatable,
        "revisionable": f.revisionable,
        "read_only": f.read_only,
        "computed": f.computed,
        "has_custom_storage": f.custom_storage,
        "settings": php(&f.settings()),
        "default_value": php(&f.default_value),
        "default_value_callback": f.default_value_callback,
        "constraints": php(&f.list_definition().get_constraints()),
        "item_constraints": php(&f.item_definition().get_constraints()),
        "main_property": f.main_property(),
        "properties": properties(&f.property_definitions()),
        "columns": if f.custom_storage { J::Null } else { php(&f.columns()) },
    })
}

fn storages(t: &EntityTypeDefinition, php_type: &J) -> Vec<FieldStorage> {
    let mut out: Vec<FieldStorage> = t
        .base_field_definitions()
        .iter()
        .map(|f| FieldStorage::from_base_field(t.id, f))
        .collect();
    for f in php_type["configurable_fields"].as_array().unwrap() {
        let settings = match from_json(&f["settings"]) {
            Value::Array(a) => a,
            _ => PhpArray::new(),
        };
        out.push(FieldStorage::configurable(
            f["name"].as_str().unwrap(),
            f["type"].as_str().unwrap(),
            f["cardinality"].as_i64().unwrap(),
            &settings,
            f["unique_storage_id"].as_str().unwrap(),
        ));
    }
    out
}

#[test]
fn entity_types_match_php() {
    let f = fixture();
    // `comment` is not enabled on the reference site: its golden comes from
    // the comment scratch site (`fixtures/definitions_comment.json`).
    let comment: J =
        serde_json::from_str(include_str!("fixtures/definitions_comment.json")).unwrap();
    // `media` likewise, from the media scratch site.
    let media: J = serde_json::from_str(include_str!("fixtures/definitions_media.json")).unwrap();
    // `content_moderation_state` from the content_moderation scratch site.
    let cm: J =
        serde_json::from_str(include_str!("fixtures/definitions_content_moderation.json")).unwrap();
    let mut php_types: Vec<J> = f["entity_types"].as_array().unwrap().clone();
    php_types.extend(comment["entity_types"].as_array().unwrap().iter().cloned());
    php_types.extend(media["entity_types"].as_array().unwrap().iter().cloned());
    php_types.extend(cm["entity_types"].as_array().unwrap().iter().cloned());
    // `workspace` from the workspaces scratch site (pm_workspaces.sh).
    let ws: J = serde_json::from_str(include_str!("fixtures/definitions_workspaces.json")).unwrap();
    php_types.extend(ws["entity_types"].as_array().unwrap().iter().cloned());
    php_types.sort_by(|a, b| a["id"].as_str().cmp(&b["id"].as_str()));
    let php_types = &php_types;
    let ids: Vec<&str> = php_types
        .iter()
        .map(|t| t["id"].as_str().unwrap())
        .collect();
    let rust_ids: Vec<&str> = entity_types().iter().map(|t| t.id).collect();
    assert_eq!(rust_ids, ids);
    let mut errors = Vec::new();
    let mut fields = 0;
    let mut tables = 0;
    for p in php_types {
        let id = p["id"].as_str().unwrap();
        let t = entity_type(id).unwrap();
        let rust = json!({
            "provider": t.provider,
            "label": t.label,
            "entity_keys": pairs(t.keys),
            "revision_metadata_keys": pairs(t.revision_metadata_keys),
            "base_table": t.base_table,
            "data_table": t.data_table,
            "revision_table": t.revision_table,
            "revision_data_table": t.revision_data_table,
            "translatable": t.translatable,
            "revisionable": t.revisionable,
            "bundle_entity_type": t.bundle_entity_type,
            "admin_permission": t.admin_permission.map_or(json!(false), |p| json!(p)),
            "constraints": php(&(t.constraints)()),
        });
        for (k, v) in rust.as_object().unwrap() {
            diff(&mut errors, format!("{id}.{k}"), v, &p[k]);
        }
        let rust_fields = t.base_field_definitions();
        let php_fields = p["base_fields"].as_array().unwrap();
        let names: Vec<&str> = rust_fields.iter().map(|f| f.name.as_str()).collect();
        let php_names: Vec<&str> = php_fields
            .iter()
            .map(|f| f["name"].as_str().unwrap())
            .collect();
        diff(
            &mut errors,
            format!("{id} base field names"),
            &json!(names),
            &json!(php_names),
        );
        for (rf, pf) in rust_fields.iter().zip(php_fields) {
            let r = base_field_json(rf);
            for (k, v) in r.as_object().unwrap() {
                diff(&mut errors, format!("{id}.{}.{k}", rf.name), v, &pf[k]);
            }
            fields += 1;
        }
        // Table mapping.
        let mapping = TableMapping::create(t, storages(t, p), "");
        let mut rust_tables: Vec<&str> = mapping.tables().iter().map(|t| t.name.as_str()).collect();
        let mut php_tables: Vec<&str> = p["tables"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap())
            .collect();
        // Dedicated tables follow the installed definitions order (install
        // history); compare them as a set.
        rust_tables.sort_unstable();
        php_tables.sort_unstable();
        diff(
            &mut errors,
            format!("{id} tables"),
            &json!(rust_tables),
            &json!(php_tables),
        );
        for pt in p["tables"].as_array().unwrap() {
            let name = pt["name"].as_str().unwrap();
            let Some(rt) = mapping.table(name) else {
                continue;
            };
            let rust_fields: serde_json::Map<String, J> = rt
                .fields
                .iter()
                .map(|f| {
                    let cols: serde_json::Map<String, J> = mapping
                        .column_names(f)
                        .into_iter()
                        .map(|(p, c)| (p, json!(c)))
                        .collect();
                    (f.clone(), J::Object(cols))
                })
                .collect();
            diff(
                &mut errors,
                format!("{id} table {name} fields"),
                &J::Object(rust_fields),
                &pt["fields"],
            );
            diff(
                &mut errors,
                format!("{id} table {name} columns"),
                &json!(mapping.all_columns(name)),
                &pt["columns"],
            );
            diff(
                &mut errors,
                format!("{id} table {name} extra"),
                &json!(rt.extra_columns),
                &pt["extra_columns"],
            );
            tables += 1;
        }
    }
    assert!(
        errors.is_empty(),
        "{} differences:\n{}",
        errors.len(),
        errors.join("\n")
    );
    assert_eq!((fields, tables), (170, 56));
}

/// The `workspace` revision metadata field that workspaces adds to every
/// supported entity type, and the revision tables with it (golden from the workspaces scratch site).
#[test]
fn workspace_revision_field_matches_php() {
    let ws: J = serde_json::from_str(include_str!("fixtures/definitions_workspaces.json")).unwrap();
    let golden = ws["workspace_field"].as_object().unwrap();
    let site_types = fixture();
    let mut supported: Vec<&str> = entity_types()
        .iter()
        .filter(|t| rupal_entity::workspaces::is_entity_type_supported(t))
        .map(|t| t.id)
        .filter(|id| {
            site_types["entity_types"]
                .as_array()
                .unwrap()
                .iter()
                .any(|p| p["id"] == *id)
        })
        .collect();
    supported.sort_unstable();
    let mut keys: Vec<&str> = golden.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(supported, keys);
    let field = rupal_entity::workspaces::revision_metadata_field().name("workspace");
    let mut errors = Vec::new();
    for (id, g) in golden {
        let t = entity_type(id).unwrap();
        for (k, v) in base_field_json(&field).as_object().unwrap() {
            diff(
                &mut errors,
                format!("{id}.workspace.{k}"),
                v,
                &g["field"][k],
            );
        }
        let mut storages: Vec<FieldStorage> = t
            .base_field_definitions()
            .iter()
            .map(|f| FieldStorage::from_base_field(t.id, f))
            .collect();
        storages.push(FieldStorage::from_base_field(t.id, &field));
        let mapping = TableMapping::create(t, storages, "");
        let name = g["revision_table"]["name"].as_str().unwrap();
        diff(
            &mut errors,
            format!("{id} revision table columns"),
            &json!(mapping.all_columns(name)),
            &g["revision_table"]["columns"],
        );
    }
    assert!(errors.is_empty(), "{}", errors.join("\n"));
}
