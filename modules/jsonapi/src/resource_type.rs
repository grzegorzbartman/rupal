//! `ResourceTypeRepository`: one resource type per entity type and bundle of
//! the enabled modules (`node--article`, `user--user`, `node_type--node_type`)
//! with its fields (`ResourceTypeAttribute`, `ResourceTypeRelationship`).
//! Built from config objects only, so the route subscriber (at boot) and the
//! controllers (per request) build the same repository.

use std::collections::BTreeMap;

use rupal_config::entity::ConfigEntityType;
use rupal_entity::entity_type::EntityTypeDefinition;
use rupal_php_compat::{PhpArray, Value};

/// The config prefixes the repository reads (`RouteConfigPrefix`).
pub const CONFIG_PREFIXES: &[&str] = &[
    "core.extension",
    "node.type.",
    "taxonomy.vocabulary.",
    "block_content.type.",
    "field.field.",
    "field.storage.",
    "workflows.workflow.",
];

/// The entity type of a resource type.
#[derive(Debug, Clone)]
pub enum Kind {
    /// A content entity type.
    Content(&'static EntityTypeDefinition),
    /// A config entity type.
    Config(Box<ConfigEntityType>),
}

/// `ResourceTypeField`.
#[derive(Debug, Clone)]
pub struct Field {
    /// The field name.
    pub internal: String,
    /// The public name (`drupal_internal__nid`, `node_type`).
    pub public: String,
    /// `isFieldEnabled()`.
    pub enabled: bool,
    /// `ResourceTypeRelationship`.
    pub relationship: bool,
    /// Cardinality 1.
    pub has_one: bool,
    /// The field type (`entity_reference`, `image`).
    pub field_type: String,
    /// `target_type` of a reference field.
    pub target_type: Option<String>,
}

/// `ResourceType`.
#[derive(Debug, Clone)]
pub struct ResourceType {
    /// The entity type ID.
    pub entity_type_id: String,
    /// The bundle (the entity type ID for bundle-less types).
    pub bundle: String,
    /// `node--article`.
    pub type_name: String,
    /// `node/article`.
    pub path: String,
    /// The entity type.
    pub kind: Kind,
    /// The fields in definition order.
    pub fields: Vec<Field>,
}

impl ResourceType {
    /// `isVersionable()`: revisionable content entity types.
    #[must_use]
    pub fn versionable(&self) -> bool {
        matches!(&self.kind, Kind::Content(t) if t.revisionable && t.key("revision").is_some())
    }

    /// A field by internal name.
    #[must_use]
    pub fn field(&self, internal: &str) -> Option<&Field> {
        self.fields.iter().find(|f| f.internal == internal)
    }

    /// `getFieldByPublicName()` (enabled fields only).
    #[must_use]
    pub fn public_field(&self, public: &str) -> Option<&Field> {
        self.fields.iter().find(|f| f.enabled && f.public == public)
    }

    /// The enabled relationship fields' public names, in field order.
    #[must_use]
    pub fn relationship_names(&self) -> Vec<String> {
        self.fields
            .iter()
            .filter(|f| f.enabled && f.relationship)
            .map(|f| f.public.clone())
            .collect()
    }
}

/// The repository.
#[derive(Debug, Clone, Default)]
pub struct Repository {
    /// The resource types, sorted by type name.
    pub types: Vec<ResourceType>,
    /// The `content_moderation` module is enabled (its entity and field
    /// access hooks).
    pub content_moderation: bool,
}

/// The entity types with a bundle that a `content_moderation` workflow
/// moderates (`ModerationInformation::isModeratedEntityType()`): their
/// resource types have the computed `moderation_state` field.
fn moderated_entity_types(config: &BTreeMap<String, PhpArray>) -> Vec<String> {
    let mut out = Vec::new();
    for (name, data) in config {
        if !name.starts_with("workflows.workflow.")
            || data.get("type").and_then(Value::as_str) != Some("content_moderation")
        {
            continue;
        }
        let Some(Value::Array(types)) = data
            .get("type_settings")
            .and_then(|s| s.get("entity_types"))
        else {
            continue;
        };
        for (k, bundles) in types.iter() {
            if matches!(bundles, Value::Array(b) if !b.is_empty()) {
                out.push(String::from_utf8_lossy(&k.to_php_string()).into_owned());
            }
        }
    }
    out
}

fn text(v: Option<&Value>) -> String {
    v.and_then(rupal_typed_data::php::to_string)
        .unwrap_or_default()
}

/// Field types whose item class is an `EntityReferenceItem`
/// (`isReferenceFieldDefinition()`).
#[must_use]
pub fn is_reference_type(field_type: &str) -> bool {
    matches!(field_type, "entity_reference" | "image" | "file")
}

impl Repository {
    /// Builds the repository from the config objects of [`CONFIG_PREFIXES`].
    #[must_use]
    pub fn build(config: &BTreeMap<String, PhpArray>) -> Self {
        let modules: Vec<String> = match config.get("core.extension").and_then(|c| c.get("module"))
        {
            Some(Value::Array(m)) => m
                .iter()
                .map(|(k, _)| String::from_utf8_lossy(&k.to_php_string()).into_owned())
                .collect(),
            _ => Vec::new(),
        };
        let enabled = |p: &str| p == "core" || modules.iter().any(|m| m == p);
        let content_moderation = enabled("content_moderation");
        let moderated = if content_moderation {
            moderated_entity_types(config)
        } else {
            Vec::new()
        };
        let mut types = Vec::new();
        for t in rupal_entity::entity_type::entity_types() {
            // `ResourceType::isInternal()`: core's one internal content
            // entity type (`internal: TRUE`) has no resource type.
            if !enabled(t.provider) || t.id == "content_moderation_state" {
                continue;
            }
            let bundle_prefix = match t.id {
                "node" => Some("node.type."),
                "taxonomy_term" => Some("taxonomy.vocabulary."),
                "block_content" => Some("block_content.type."),
                _ => None,
            };
            let bundles: Vec<String> = match bundle_prefix {
                Some(p) => config
                    .keys()
                    .filter_map(|k| k.strip_prefix(p).map(str::to_owned))
                    .collect(),
                None => vec![t.id.to_owned()],
            };
            let moderation = moderated.iter().any(|m| m == t.id);
            for bundle in bundles {
                types.push(content_type(t, &bundle, config, moderation));
            }
        }
        for c in rupal_config::entity::core_config_entity_types() {
            if !enabled(c.provider()) {
                continue;
            }
            types.push(config_type(c));
        }
        types.sort_by(|a, b| a.type_name.cmp(&b.type_name));
        Self {
            types,
            content_moderation,
        }
    }

    /// The resource type with this type name.
    #[must_use]
    pub fn get(&self, type_name: &str) -> Option<&ResourceType> {
        self.types.iter().find(|t| t.type_name == type_name)
    }

    /// The resource type of an entity type and bundle.
    #[must_use]
    pub fn get_by(&self, entity_type: &str, bundle: &str) -> Option<&ResourceType> {
        self.types
            .iter()
            .find(|t| t.entity_type_id == entity_type && t.bundle == bundle)
    }
}

fn content_type(
    t: &'static EntityTypeDefinition,
    bundle: &str,
    config: &BTreeMap<String, PhpArray>,
    moderation: bool,
) -> ResourceType {
    let id_key = t.key("id").unwrap_or("id");
    let uuid_key = t.key("uuid");
    let revision_key = if t.revisionable {
        t.key("revision")
    } else {
        None
    };
    let mut fields = Vec::new();
    let mut push = |name: &str, field_type: &str, cardinality: i64, target: Option<String>| {
        let (public, enabled) = if Some(name) == uuid_key && name != "id" {
            (name.to_owned(), false)
        } else if name == id_key || Some(name) == revision_key {
            (format!("drupal_internal__{name}"), true)
        } else if name == "id" || name == "type" {
            (format!("{}_{name}", t.id), true)
        } else {
            (name.to_owned(), true)
        };
        let relationship = is_reference_type(field_type)
            && !(name == id_key || Some(name) == revision_key || Some(name) == uuid_key);
        fields.push(Field {
            internal: name.to_owned(),
            public,
            // Internal fields (`revision_default`) are never normalized.
            enabled: enabled && name != "revision_default",
            relationship,
            has_one: cardinality == 1,
            field_type: field_type.to_owned(),
            target_type: target,
        });
    };
    for f in t.base_field_definitions() {
        let target = f
            .settings()
            .get("target_type")
            .map(|v| text(Some(v)))
            .or_else(|| matches!(f.field_type, "image" | "file").then(|| "file".to_owned()));
        // content_moderation's hook_entity_base_field_info() comes before
        // path's (module order): `moderation_state` (a computed `string`)
        // before `path`.
        if moderation && f.name == "path" {
            push(rupal_entity::save::MODERATION_STATE, "string", 1, None);
        }
        push(&f.name, f.field_type, f.cardinality, target);
    }
    if moderation && t.base_field("path").is_none() {
        push(rupal_entity::save::MODERATION_STATE, "string", 1, None);
    }
    let prefix = format!("field.field.{}.{bundle}.", t.id);
    for (name, data) in config.iter() {
        if !name.starts_with(&prefix) {
            continue;
        }
        let field_name = text(data.get("field_name"));
        let storage = config.get(&format!("field.storage.{}.{field_name}", t.id));
        let field_type = text(data.get("field_type"));
        let cardinality = storage
            .and_then(|s| s.get("cardinality"))
            .map(|v| text(Some(v)).parse().unwrap_or(1))
            .unwrap_or(1);
        let target = storage
            .and_then(|s| s.get("settings"))
            .and_then(|s| s.get("target_type"))
            .map(|v| text(Some(v)))
            .or_else(|| matches!(field_type.as_str(), "image" | "file").then(|| "file".to_owned()));
        push(&field_name, &field_type, cardinality, target);
    }
    ResourceType {
        entity_type_id: t.id.to_owned(),
        bundle: bundle.to_owned(),
        type_name: format!("{}--{bundle}", t.id),
        path: format!("{}/{bundle}", t.id),
        kind: Kind::Content(t),
        fields,
    }
}

fn config_type(c: ConfigEntityType) -> ResourceType {
    let id = c.id().to_owned();
    let id_key = c.key("id").unwrap_or("id").to_owned();
    let mut fields = vec![
        Field {
            internal: "uuid".into(),
            public: "uuid".into(),
            enabled: false,
            relationship: false,
            has_one: true,
            field_type: String::new(),
            target_type: None,
        },
        Field {
            internal: id_key.clone(),
            public: format!("drupal_internal__{id_key}"),
            enabled: true,
            relationship: false,
            has_one: true,
            field_type: String::new(),
            target_type: None,
        },
        Field {
            internal: "_core".into(),
            public: "_core".into(),
            enabled: false,
            relationship: false,
            has_one: true,
            field_type: String::new(),
            target_type: None,
        },
    ];
    if let Some(props) = c.properties_to_export() {
        for (_, name) in props {
            if fields.iter().any(|f| f.internal == name) {
                continue;
            }
            let public = if name == "id" || name == "type" {
                format!("{id}_{name}")
            } else {
                name.clone()
            };
            fields.push(Field {
                internal: name,
                public,
                enabled: true,
                relationship: false,
                has_one: true,
                field_type: String::new(),
                target_type: None,
            });
        }
    }
    ResourceType {
        entity_type_id: id.clone(),
        bundle: id.clone(),
        type_name: format!("{id}--{id}"),
        path: format!("{id}/{id}"),
        kind: Kind::Config(Box::new(c)),
        fields,
    }
}
