//! `LayoutTempstoreRepository`: the layouts
//! being edited, in the shared tempstore collections
//! `tempstore.shared.layout_builder.section_storage.<overrides|defaults>`
//! (`key_value_expire`), and the sample entities of the defaults page in
//! `tempstore.shared.layout_builder.sample_entity`.
//!
//! A row is PHP's serialized `stdClass {owner, data, updated}`; `data` is
//! `['section_storage' => <OverridesSectionStorage|DefaultsSectionStorage>]`
//! with the plugin definition and the contexts: for overrides the `Node`
//! (its raw values; the sections are the `layout_builder__layout` items),
//! for defaults the `LayoutBuilderEntityViewDisplay` (the sections are
//! `third_party_settings.layout_builder.sections`). Rupal reads PHP's rows
//! with a class allowlist ([`ALLOWED_CLASSES`]) and keeps the object tree as
//! read: a change replaces the sections only, so a row that one side wrote
//! and the other changed keeps every other byte. A row that Rupal makes
//! (the first visit of a layout page) is built like PHP builds it on that
//! visit (`PrepareLayout`), so both sides write the same bytes
//! (golden: `tests/fixtures/tempstore/`).

use std::sync::Arc;

use rupal_database::{Connection, Value as DbValue};
use rupal_kernel::TimeInterface;
use rupal_php_compat::{
    ArrayKey, ClassAllowlist, ClassName, PhpArray, PhpObject, UnserializeOptions, Value, serialize,
    unserialize_with,
};

use crate::section::{COMPONENT_CLASS, SECTION_CLASS, Section, SectionError};
use crate::storage::{FIELD_NAME, StorageKind};

/// The classes of a Layout Builder tempstore row that Rupal reads.
pub const ALLOWED_CLASSES: &[&str] = &[
    "stdClass",
    SECTION_CLASS,
    COMPONENT_CLASS,
    OVERRIDES_CLASS,
    DEFAULTS_CLASS,
    DEFINITION_CLASS,
    "Drupal\\Core\\Plugin\\Context\\ContextDefinition",
    "Drupal\\Core\\Plugin\\Context\\EntityContextDefinition",
    "Drupal\\Core\\Plugin\\Context\\Context",
    "Drupal\\Core\\Plugin\\Context\\EntityContext",
    "Drupal\\Core\\StringTranslation\\TranslatableMarkup",
    "Drupal\\Core\\Entity\\Plugin\\DataType\\EntityAdapter",
    "Drupal\\Core\\Entity\\Plugin\\DataType\\ConfigEntityAdapter",
    "Drupal\\Core\\Entity\\TypedData\\EntityDataDefinition",
    "Drupal\\Core\\TypedData\\DataDefinition",
    "Drupal\\Core\\TypedData\\Plugin\\DataType\\StringData",
    "Drupal\\Core\\Cache\\CacheableMetadata",
    NODE_CLASS,
    DISPLAY_CLASS,
];

/// `OverridesSectionStorage`.
pub const OVERRIDES_CLASS: &str =
    "Drupal\\layout_builder\\Plugin\\SectionStorage\\OverridesSectionStorage";
/// `DefaultsSectionStorage`.
pub const DEFAULTS_CLASS: &str =
    "Drupal\\layout_builder\\Plugin\\SectionStorage\\DefaultsSectionStorage";
const DEFINITION_CLASS: &str = "Drupal\\layout_builder\\SectionStorage\\SectionStorageDefinition";
/// The node entity class.
pub const NODE_CLASS: &str = "Drupal\\node\\Entity\\Node";
/// The entity view display class with Layout Builder.
pub const DISPLAY_CLASS: &str = "Drupal\\layout_builder\\Entity\\LayoutBuilderEntityViewDisplay";
const CONTEXT_DEFINITION: &str = "Drupal\\Core\\Plugin\\Context\\ContextDefinition";
const ENTITY_CONTEXT_DEFINITION: &str = "Drupal\\Core\\Plugin\\Context\\EntityContextDefinition";
const MARKUP: &str = "Drupal\\Core\\StringTranslation\\TranslatableMarkup";
const CACHEABLE: &str = "Drupal\\Core\\Cache\\CacheableMetadata";

/// `$settings['tempstore_expire']` default (one week).
pub const DEFAULT_EXPIRE: i64 = 604_800;

/// The collection prefix (`LayoutTempstoreRepository::getTempstore()`).
pub const COLLECTION_PREFIX: &str = "tempstore.shared.layout_builder.section_storage.";
/// The sample entity collection (`LayoutBuilderSampleEntityGenerator`).
pub const SAMPLE_COLLECTION: &str = "tempstore.shared.layout_builder.sample_entity";

/// An error of the Layout Builder tempstore.
#[derive(Debug, thiserror::Error)]
pub enum TempstoreError {
    /// A database error.
    #[error("layout tempstore: {0}")]
    Database(String),
    /// A row that Rupal cannot read.
    #[error("layout tempstore item: {0}")]
    Format(String),
    /// The semaphore could not be acquired (PHP `TempStoreException`).
    #[error("{0}")]
    Lock(String),
    /// Invalid section data.
    #[error(transparent)]
    Section(#[from] SectionError),
}

fn db(e: impl std::fmt::Display) -> TempstoreError {
    TempstoreError::Database(e.to_string())
}

fn format(message: impl Into<String>) -> TempstoreError {
    TempstoreError::Format(message.into())
}

// PHP value builders ---------------------------------------------------------

fn protected(name: &str) -> ArrayKey {
    let mut k = b"\0*\0".to_vec();
    k.extend_from_slice(name.as_bytes());
    ArrayKey::Str(k)
}

fn object(class: &str, props: Vec<(ArrayKey, Value)>) -> Value {
    let mut p = PhpArray::new();
    for (k, v) in props {
        p.insert(k, v);
    }
    Value::Object(PhpObject {
        class: ClassName::new(class),
        props: p,
    })
}

fn arr(items: Vec<(&str, Value)>) -> Value {
    let mut a = PhpArray::new();
    for (k, v) in items {
        a.insert(k, v);
    }
    Value::Array(a)
}

fn empty() -> Value {
    Value::Array(PhpArray::new())
}

fn list(items: Vec<Value>) -> Value {
    let mut a = PhpArray::new();
    for v in items {
        a.push(v);
    }
    Value::Array(a)
}

fn tdm() -> Value {
    arr(vec![("typedDataManager", Value::str("typed_data_manager"))])
}

fn markup(s: &str) -> Value {
    object(
        MARKUP,
        vec![
            (protected("string"), Value::str(s)),
            (protected("arguments"), empty()),
            (protected("options"), empty()),
        ],
    )
}

/// A (`Entity`)`ContextDefinition`: the properties up to `constraints`, then
/// `_serviceIds`/`_entityStorages` and, when the typed data manager was
/// never asked for, `typedDataManager` `NULL` (10 properties) instead of an
/// entry in `_serviceIds` (9 properties).
struct Definition<'a> {
    class: &'a str,
    data_type: &'a str,
    label: Value,
    default_value: Value,
    constraints: Value,
    sleeping_manager: bool,
}

impl Definition<'_> {
    fn build(self) -> Value {
        let mut props = vec![
            (protected("dataType"), Value::str(self.data_type)),
            (protected("label"), self.label),
            (protected("description"), Value::Null),
            (protected("isMultiple"), Value::Bool(false)),
            (protected("isRequired"), Value::Bool(true)),
            (protected("defaultValue"), self.default_value),
            (protected("constraints"), self.constraints),
        ];
        if self.sleeping_manager {
            props.push((protected("_serviceIds"), empty()));
            props.push((protected("_entityStorages"), empty()));
            props.push((protected("typedDataManager"), Value::Null));
        } else {
            props.push((protected("_serviceIds"), tdm()));
            props.push((protected("_entityStorages"), empty()));
        }
        object(self.class, props)
    }
}

fn cacheable(tags: &[String]) -> Value {
    object(
        CACHEABLE,
        vec![
            (protected("cacheContexts"), empty()),
            (
                protected("cacheTags"),
                list(tags.iter().map(|t| Value::str(t)).collect()),
            ),
            (protected("cacheMaxAge"), Value::Int(-1)),
        ],
    )
}

/// The `view_mode` context (`Context` with a `StringData`).
fn view_mode_context(definition: Value, view_mode: &str) -> Value {
    let data_definition = object(
        "Drupal\\Core\\TypedData\\DataDefinition",
        vec![(
            protected("definition"),
            arr(vec![
                ("type", Value::str("string")),
                ("label", Value::Null),
                ("description", Value::Null),
                ("required", Value::Bool(true)),
                (
                    "constraints",
                    arr(vec![("PrimitiveType", empty()), ("NotNull", empty())]),
                ),
            ]),
        )],
    );
    // The `label` of the data definition is the context definition's label.
    let data_definition = match (&definition, data_definition) {
        (Value::Object(d), Value::Object(mut dd)) => {
            if let Some(label) = d.prop("label").cloned()
                && let Some(Value::Array(def)) = dd.props.get_mut(protected("definition"))
            {
                def.insert("label", label);
            }
            Value::Object(dd)
        }
        (_, dd) => dd,
    };
    object(
        "Drupal\\Core\\Plugin\\Context\\Context",
        vec![
            (protected("contextValue"), Value::Null),
            (protected("contextDefinition"), definition),
            (
                protected("contextData"),
                object(
                    "Drupal\\Core\\TypedData\\Plugin\\DataType\\StringData",
                    vec![
                        (protected("definition"), data_definition),
                        (protected("name"), Value::Null),
                        (protected("parent"), Value::Null),
                        (protected("_serviceIds"), tdm()),
                        (protected("_entityStorages"), empty()),
                        (protected("stringTranslation"), Value::Null),
                        (protected("value"), Value::str(view_mode)),
                    ],
                ),
            ),
            (protected("cacheabilityMetadata"), cacheable(&[])),
            (protected("_serviceIds"), tdm()),
            (protected("_entityStorages"), empty()),
        ],
    )
}

fn entity_data_definition(adapter_class: &str, label: Value, constraints: Value) -> Value {
    object(
        "Drupal\\Core\\Entity\\TypedData\\EntityDataDefinition",
        vec![
            (
                protected("definition"),
                arr(vec![
                    ("class", Value::str(adapter_class)),
                    ("label", label),
                    ("constraints", constraints),
                    ("internal", Value::Bool(false)),
                    ("provider", Value::str("core")),
                    ("id", Value::str("entity")),
                    (
                        "deriver",
                        Value::str(
                            "Drupal\\Core\\Entity\\Plugin\\DataType\\Deriver\\EntityDeriver",
                        ),
                    ),
                    ("description", Value::Null),
                    (
                        "definition_class",
                        Value::str("Drupal\\Core\\Entity\\TypedData\\EntityDataDefinition"),
                    ),
                    (
                        "list_class",
                        Value::str("Drupal\\Core\\TypedData\\Plugin\\DataType\\ItemList"),
                    ),
                    (
                        "list_definition_class",
                        Value::str("Drupal\\Core\\TypedData\\ListDataDefinition"),
                    ),
                    ("unwrap_for_canonical_representation", Value::Bool(true)),
                    ("required", Value::Bool(true)),
                ]),
            ),
            (protected("dataType"), Value::Null),
        ],
    )
}

fn plugin_definition(kind: StorageKind, context_definitions: Value) -> Value {
    let (id, class, weight, handles) = match kind {
        StorageKind::Overrides => ("overrides", OVERRIDES_CLASS, -20, true),
        StorageKind::Defaults => ("defaults", DEFAULTS_CLASS, 20, false),
    };
    object(
        DEFINITION_CLASS,
        vec![
            (protected("id"), Value::str(id)),
            (protected("class"), Value::str(class)),
            (protected("provider"), Value::Null),
            (protected("weight"), Value::Int(weight)),
            (
                protected("additional"),
                arr(vec![
                    ("handles_permission_check", Value::Bool(handles)),
                    ("allow_inline_blocks", Value::Bool(true)),
                ]),
            ),
            (protected("contextDefinitions"), context_definitions),
        ],
    )
}

fn storage_object(
    kind: StorageKind,
    definition: Value,
    service_ids: Value,
    context: Value,
) -> Value {
    let (id, class) = match kind {
        StorageKind::Overrides => ("overrides", OVERRIDES_CLASS),
        StorageKind::Defaults => ("defaults", DEFAULTS_CLASS),
    };
    object(
        class,
        vec![
            (protected("pluginId"), Value::str(id)),
            (protected("pluginDefinition"), definition),
            (protected("configuration"), empty()),
            (protected("stringTranslation"), Value::Null),
            (protected("_serviceIds"), service_ids),
            (protected("_entityStorages"), empty()),
            (protected("messenger"), Value::Null),
            (protected("context"), context),
        ],
    )
}

// Reference numbers -------------------------------------------------------------

/// The `r:` number of the value at `path` (pre-order position of PHP's
/// serializer, the root is 1): array keys or property names.
fn index_of(root: &Value, path: &[&str]) -> Option<u64> {
    fn count(v: &Value) -> u64 {
        1 + match v {
            Value::Array(a) => a.iter().map(|(_, v)| count(v)).sum(),
            Value::Object(o) => o.props.iter().map(|(_, v)| count(v)).sum(),
            _ => 0,
        }
    }
    let mut n = 1;
    let mut cur = root;
    for seg in path {
        let entries: Vec<(&ArrayKey, &Value)> = match cur {
            Value::Array(a) => a.iter().map(|(k, v)| (k, v)).collect(),
            Value::Object(o) => o.props.iter().map(|(k, v)| (k, v)).collect(),
            _ => return None,
        };
        let mut found = None;
        for (k, v) in entries {
            n += 1;
            let name = match k {
                ArrayKey::Str(s) => unmangle(s),
                ArrayKey::Int(i) => i.to_string().into_bytes(),
            };
            if name == seg.as_bytes() {
                found = Some(v);
                break;
            }
            n += count(v) - 1;
        }
        cur = found?;
    }
    Some(n)
}

fn unmangle(raw: &[u8]) -> Vec<u8> {
    if raw.first() == Some(&0)
        && let Some(pos) = raw[1..].iter().position(|b| *b == 0)
    {
        return raw[pos + 2..].to_vec();
    }
    raw.to_vec()
}

fn get_mut<'a>(v: &'a mut Value, name: &str) -> Option<&'a mut Value> {
    let props = match v {
        Value::Array(a) => a,
        Value::Object(o) => &mut o.props,
        _ => return None,
    };
    let key = props.iter().map(|(k, _)| k.clone()).find(|k| match k {
        ArrayKey::Str(s) => unmangle(s) == name.as_bytes(),
        ArrayKey::Int(i) => i.to_string() == name,
    })?;
    props.get_mut(key)
}

fn get<'a>(v: &'a Value, name: &str) -> Option<&'a Value> {
    match v {
        Value::Array(a) => a.iter().find_map(|(k, v)| {
            let n = match k {
                ArrayKey::Str(s) => unmangle(s),
                ArrayKey::Int(i) => i.to_string().into_bytes(),
            };
            (n == name.as_bytes()).then_some(v)
        }),
        Value::Object(o) => o.prop(name),
        _ => None,
    }
}

fn path<'a>(v: &'a Value, names: &[&str]) -> Option<&'a Value> {
    names.iter().try_fold(v, |v, n| get(v, n))
}

fn path_mut<'a>(v: &'a mut Value, names: &[&str]) -> Option<&'a mut Value> {
    let mut cur = v;
    for n in names {
        cur = get_mut(cur, n)?;
    }
    Some(cur)
}

fn text(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => String::from_utf8_lossy(s).into_owned(),
        Some(Value::Int(i)) => i.to_string(),
        _ => String::new(),
    }
}

// The section storage ---------------------------------------------------------------

/// Which layout a tempstore row or a layout page is about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StorageRef {
    /// `overrides`: an entity's own layout.
    Overrides {
        /// The entity type (`node`).
        entity_type: String,
        /// The entity ID.
        id: i64,
        /// The view mode (`default`).
        view_mode: String,
        /// The language of the entity (`getTempstoreKey()`).
        langcode: String,
    },
    /// `defaults`: the layout of an entity view display.
    Defaults {
        /// The entity type of the display.
        entity_type: String,
        /// The bundle.
        bundle: String,
        /// The view mode.
        view_mode: String,
    },
}

impl StorageRef {
    /// The storage plugin.
    #[must_use]
    pub fn kind(&self) -> StorageKind {
        match self {
            Self::Overrides { .. } => StorageKind::Overrides,
            Self::Defaults { .. } => StorageKind::Defaults,
        }
    }

    /// `getStorageType()`.
    #[must_use]
    pub fn storage_type(&self) -> &'static str {
        match self {
            Self::Overrides { .. } => "overrides",
            Self::Defaults { .. } => "defaults",
        }
    }

    /// `getStorageId()` (`node.1`, `node.article.default`).
    #[must_use]
    pub fn storage_id(&self) -> String {
        match self {
            Self::Overrides {
                entity_type, id, ..
            } => format!("{entity_type}.{id}"),
            Self::Defaults {
                entity_type,
                bundle,
                view_mode,
            } => format!("{entity_type}.{bundle}.{view_mode}"),
        }
    }

    /// The tempstore key (`getTempstoreKey()` of overrides:
    /// `node.1.default.en`; the storage ID of defaults).
    #[must_use]
    pub fn tempstore_key(&self) -> String {
        match self {
            Self::Overrides {
                entity_type,
                id,
                view_mode,
                langcode,
            } => format!("{entity_type}.{id}.{view_mode}.{langcode}"),
            Self::Defaults { .. } => self.storage_id(),
        }
    }

    /// The tempstore collection.
    #[must_use]
    pub fn collection(&self) -> String {
        format!("{COLLECTION_PREFIX}{}", self.storage_type())
    }

    /// The view mode.
    #[must_use]
    pub fn view_mode(&self) -> &str {
        match self {
            Self::Overrides { view_mode, .. } | Self::Defaults { view_mode, .. } => view_mode,
        }
    }
}

/// The raw field values of a loaded entity in PHP's load order
/// (`SqlContentEntityStorage::loadFromSharedTables()` then the dedicated
/// tables): `(field, value)`, where the value is a string/NULL for a
/// single-column base field and a list of item arrays otherwise.
pub type RawValues = Vec<(String, Value)>;

/// What a new `overrides` row needs of the entity.
#[derive(Debug, Clone)]
pub struct OverrideEntity {
    /// The entity's raw values ([`RawValues`]).
    pub values: RawValues,
    /// `menu_ui` is enabled (its `MenuSettings` entity constraint).
    pub menu_ui: bool,
}

const NODE_TRANSLATABLE_KEYS: &[(&str, &str)] = &[
    ("label", "title"),
    ("langcode", "langcode"),
    ("status", "status"),
    ("published", "status"),
    ("uid", "uid"),
    ("owner", "uid"),
    ("default_langcode", "default_langcode"),
    (
        "revision_translation_affected",
        "revision_translation_affected",
    ),
];

fn raw_scalar(values: &RawValues, field: &str) -> Value {
    values
        .iter()
        .find(|(n, _)| n == field)
        .map_or(Value::Null, |(_, v)| v.clone())
}

/// The `Node` object of a loaded node as `ContentEntityBase::__sleep()`
/// writes it, with the fields that the overrides form touched turned into
/// item lists (`revision_log`: its widget; the layout field: the sections).
fn node_object(values: &RawValues, sections: &[Section]) -> Value {
    let mut v = PhpArray::new();
    let x_default = |val: Value| arr(vec![("x-default", val)]);
    for (name, raw) in values {
        let value = if name == "revision_log" {
            // `$items[0]` of the widget: an item even for NULL.
            let item = match raw {
                Value::Null => empty(),
                other => arr(vec![("value", other.clone())]),
            };
            list(vec![item])
        } else if name == FIELD_NAME {
            continue;
        } else {
            raw.clone()
        };
        v.insert(name.as_str(), x_default(value));
    }
    v.insert(FIELD_NAME, x_default(section_items(sections)));
    let entity_keys = arr(vec![
        ("bundle", raw_scalar(values, "type")),
        ("id", raw_scalar(values, "nid")),
        ("revision", raw_scalar(values, "vid")),
        ("uuid", raw_scalar(values, "uuid")),
    ]);
    let mut translatable = PhpArray::new();
    for (key, field) in NODE_TRANSLATABLE_KEYS {
        translatable.insert(*key, x_default(raw_scalar(values, field)));
    }
    let langcode = raw_scalar(values, "langcode");
    object(
        NODE_CLASS,
        vec![
            (protected("enforceIsNew"), Value::Null),
            (protected("typedData"), Value::Null),
            (protected("originalEntity"), Value::Null),
            (protected("entityTypeId"), Value::str("node")),
            (protected("cacheContexts"), empty()),
            (protected("cacheTags"), empty()),
            (protected("cacheMaxAge"), Value::Int(-1)),
            (protected("_serviceIds"), empty()),
            (protected("_entityStorages"), empty()),
            (protected("values"), Value::Array(v)),
            (protected("fields"), empty()),
            (protected("fieldDefinitions"), Value::Null),
            (protected("languages"), Value::Null),
            (protected("langcodeKey"), Value::str("langcode")),
            (
                protected("defaultLangcodeKey"),
                Value::str("default_langcode"),
            ),
            (protected("activeLangcode"), Value::str("x-default")),
            (protected("enforceDefaultTranslation"), Value::Null),
            (protected("defaultLangcode"), langcode),
            (
                protected("translations"),
                arr(vec![("x-default", arr(vec![("status", Value::Int(1))]))]),
            ),
            (protected("translationInitialize"), Value::Bool(false)),
            (protected("newRevision"), Value::Bool(false)),
            (protected("isDefaultRevision"), Value::str("1")),
            (protected("entityKeys"), entity_keys),
            (
                protected("translatableEntityKeys"),
                Value::Array(translatable),
            ),
            (protected("validated"), Value::Bool(false)),
            (protected("validationRequired"), Value::Bool(false)),
            (protected("loadedRevisionId"), raw_scalar(values, "vid")),
            (
                protected("revisionTranslationAffectedKey"),
                Value::str("revision_translation_affected"),
            ),
            (protected("enforceRevisionTranslationAffected"), empty()),
            (protected("isSyncing"), Value::Bool(false)),
            (ArrayKey::from("in_preview"), Value::Null),
        ],
    )
}

fn section_items(sections: &[Section]) -> Value {
    list(
        sections
            .iter()
            .map(|s| arr(vec![("section", s.to_php())]))
            .collect(),
    )
}

/// A new `overrides` storage object (the first visit of `/node/{nid}/layout`:
/// `PrepareLayout` copied the default sections when the node had none).
#[must_use]
pub fn new_overrides(entity: &OverrideEntity, view_mode: &str, sections: &[Section]) -> Value {
    let entity_definition = Definition {
        class: CONTEXT_DEFINITION,
        data_type: "entity",
        label: markup("Entity"),
        default_value: Value::Null,
        constraints: arr(vec![(
            "EntityHasField",
            arr(vec![("field_name", Value::str(FIELD_NAME))]),
        )]),
        sleeping_manager: true,
    }
    .build();
    let view_mode_definition = Definition {
        class: CONTEXT_DEFINITION,
        data_type: "string",
        label: markup("View mode"),
        default_value: Value::str("default"),
        constraints: empty(),
        sleeping_manager: true,
    }
    .build();
    let definition = plugin_definition(
        StorageKind::Overrides,
        arr(vec![
            ("entity", entity_definition),
            ("view_mode", view_mode_definition),
        ]),
    );
    let nid = text(Some(&raw_scalar(&entity.values, "nid")));
    let mut constraints = vec![
        ("EntityChanged", Value::Null),
        ("EntityUntranslatableFields", Value::Null),
    ];
    if entity.menu_ui {
        constraints.push(("MenuSettings", empty()));
    }
    constraints.push(("EntityType", arr(vec![("type", Value::str("node"))])));
    constraints.push(("NotNull", empty()));
    let entity_context = object(
        "Drupal\\Core\\Plugin\\Context\\EntityContext",
        vec![
            (protected("contextValue"), Value::Null),
            (
                protected("contextDefinition"),
                Definition {
                    class: ENTITY_CONTEXT_DEFINITION,
                    data_type: "entity:node",
                    label: markup("Content"),
                    default_value: Value::Null,
                    constraints: empty(),
                    sleeping_manager: false,
                }
                .build(),
            ),
            (
                protected("contextData"),
                object(
                    "Drupal\\Core\\Entity\\Plugin\\DataType\\EntityAdapter",
                    vec![
                        (
                            protected("definition"),
                            entity_data_definition(
                                "Drupal\\Core\\Entity\\Plugin\\DataType\\EntityAdapter",
                                Value::Null,
                                arr(constraints),
                            ),
                        ),
                        (protected("name"), Value::Null),
                        (protected("parent"), Value::Null),
                        (protected("_serviceIds"), tdm()),
                        (protected("_entityStorages"), empty()),
                        (protected("stringTranslation"), Value::Null),
                        (protected("entity"), node_object(&entity.values, sections)),
                    ],
                ),
            ),
            (
                protected("cacheabilityMetadata"),
                cacheable(&[format!("node:{nid}")]),
            ),
            (protected("_serviceIds"), tdm()),
            (protected("_entityStorages"), empty()),
        ],
    );
    let view_mode_context_definition = Definition {
        class: CONTEXT_DEFINITION,
        data_type: "string",
        label: Value::Null,
        default_value: Value::Null,
        constraints: empty(),
        sleeping_manager: false,
    }
    .build();
    let context = arr(vec![
        ("entity", entity_context),
        (
            "view_mode",
            view_mode_context(view_mode_context_definition, view_mode),
        ),
    ]);
    let service_ids = arr(vec![
        ("entityTypeManager", Value::str("entity_type.manager")),
        ("entityFieldManager", Value::str("entity_field.manager")),
        ("entityRepository", Value::str("entity.repository")),
        ("currentUser", Value::str("current_user")),
        (
            "sectionStorageManager",
            Value::str("plugin.manager.layout_builder.section_storage"),
        ),
    ]);
    let mut storage = storage_object(StorageKind::Overrides, definition, service_ids, context);
    // The entity data definition's label is the context definition's label
    // object (`r:`).
    let label_ref = index_of(
        &item_wrapper(Value::Null, storage.clone(), 0),
        &[
            "data",
            "section_storage",
            "context",
            "entity",
            "contextDefinition",
            "label",
        ],
    );
    if let (Some(n), Some(Value::Array(def))) = (
        label_ref,
        path_mut(
            &mut storage,
            &[
                "context",
                "entity",
                "contextData",
                "definition",
                "definition",
            ],
        ),
    ) {
        def.insert("label", Value::ObjectReference(n));
    }
    storage
}

/// The `stdClass` item of a storage object (owner, data, updated).
fn item_wrapper(owner: Value, storage: Value, updated: i64) -> Value {
    object(
        "stdClass",
        vec![
            (ArrayKey::from("owner"), owner),
            (
                ArrayKey::from("data"),
                arr(vec![("section_storage", storage)]),
            ),
            (ArrayKey::from("updated"), Value::Int(updated)),
        ],
    )
}

/// The entity view display as `LayoutBuilderEntityViewDisplay` objects
/// serialize (`ConfigEntityBase::__sleep()`, `EntityDisplayBase`): `config`
/// is the display's config (after `init()`: see [`display_init`]), the
/// sections replace `third_party_settings.layout_builder.sections`.
fn display_object(config: &PhpArray, sections: &[Section]) -> Value {
    let get_v = |k: &str| config.get(k).cloned().unwrap_or(Value::Null);
    let mut third = match config.get("third_party_settings") {
        Some(Value::Array(a)) => a.clone(),
        _ => PhpArray::new(),
    };
    if let Some(Value::Array(lb)) = third.get_mut("layout_builder") {
        lb.insert(
            "sections",
            list(sections.iter().map(Section::to_php).collect()),
        );
    }
    let keys = [
        "uuid",
        "langcode",
        "status",
        "dependencies",
        "third_party_settings",
        "id",
        "targetEntityType",
        "bundle",
        "mode",
        "content",
        "hidden",
        "entityTypeId",
        "enforceIsNew",
        "_serializedKeys",
        "initialized",
    ];
    let mut props = vec![
        (protected("uuid"), get_v("uuid")),
        (protected("langcode"), get_v("langcode")),
        (protected("status"), get_v("status")),
        (protected("dependencies"), get_v("dependencies")),
        (protected("third_party_settings"), Value::Array(third)),
        (protected("id"), get_v("id")),
        (protected("targetEntityType"), get_v("targetEntityType")),
        (protected("bundle"), get_v("bundle")),
        (protected("mode"), get_v("mode")),
        (protected("content"), get_v("content")),
        (protected("hidden"), get_v("hidden")),
        (protected("entityTypeId"), Value::str("entity_view_display")),
        (protected("enforceIsNew"), Value::Null),
    ];
    props.push((
        ArrayKey::from("_serializedKeys"),
        list(keys.iter().map(|k| Value::str(k)).collect()),
    ));
    props.push((protected("initialized"), Value::Bool(true)));
    object(DISPLAY_CLASS, props)
}

/// A new `defaults` storage object (the first visit of the defaults
/// layout page). `config` is the display's config after `init()`.
#[must_use]
pub fn new_defaults(config: &PhpArray, sections: &[Section]) -> Value {
    let display_definition = Definition {
        class: ENTITY_CONTEXT_DEFINITION,
        data_type: "entity:entity_view_display",
        label: markup("Entity view display"),
        default_value: Value::Null,
        constraints: empty(),
        sleeping_manager: true,
    }
    .build();
    let view_mode_definition = Definition {
        class: CONTEXT_DEFINITION,
        data_type: "string",
        label: markup("View mode"),
        default_value: Value::str("default"),
        constraints: empty(),
        sleeping_manager: false,
    }
    .build();
    let definition = plugin_definition(
        StorageKind::Defaults,
        arr(vec![
            ("display", display_definition),
            ("view_mode", view_mode_definition),
        ]),
    );
    let display_id = text(config.get("id"));
    let display_context = object(
        "Drupal\\Core\\Plugin\\Context\\EntityContext",
        vec![
            (protected("contextValue"), Value::Null),
            (
                protected("contextDefinition"),
                Definition {
                    class: ENTITY_CONTEXT_DEFINITION,
                    data_type: "entity:entity_view_display",
                    label: markup("Entity view display"),
                    default_value: Value::Null,
                    constraints: empty(),
                    sleeping_manager: false,
                }
                .build(),
            ),
            (
                protected("contextData"),
                object(
                    "Drupal\\Core\\Entity\\Plugin\\DataType\\ConfigEntityAdapter",
                    vec![
                        (
                            protected("definition"),
                            entity_data_definition(
                                "Drupal\\Core\\Entity\\Plugin\\DataType\\ConfigEntityAdapter",
                                Value::Null,
                                arr(vec![
                                    (
                                        "ImmutableProperties",
                                        arr(vec![(
                                            "properties",
                                            list(
                                                ["id", "targetEntityType", "bundle", "mode"]
                                                    .iter()
                                                    .map(|s| Value::str(s))
                                                    .collect(),
                                            ),
                                        )]),
                                    ),
                                    (
                                        "EntityType",
                                        arr(vec![("type", Value::str("entity_view_display"))]),
                                    ),
                                    ("NotNull", empty()),
                                ]),
                            ),
                        ),
                        (protected("name"), Value::Null),
                        (protected("parent"), Value::Null),
                        (protected("_serviceIds"), tdm()),
                        (protected("_entityStorages"), empty()),
                        (protected("stringTranslation"), Value::Null),
                        (protected("entity"), display_object(config, sections)),
                        (protected("typedConfigManager"), Value::Null),
                    ],
                ),
            ),
            (
                protected("cacheabilityMetadata"),
                cacheable(&[format!("config:core.entity_view_display.{display_id}")]),
            ),
            (protected("_serviceIds"), tdm()),
            (protected("_entityStorages"), empty()),
        ],
    );
    let context = arr(vec![
        ("display", display_context),
        // The `view_mode` context reuses the plugin definition's context
        // definition object (`r:`), filled in below.
        (
            "view_mode",
            view_mode_context(Value::Null, &text(config.get("mode"))),
        ),
    ]);
    let service_ids = arr(vec![
        (
            "sampleEntityGenerator",
            Value::str("layout_builder.sample_entity_generator"),
        ),
        ("entityTypeManager", Value::str("entity_type.manager")),
        (
            "entityTypeBundleInfo",
            Value::str("entity_type.bundle.info"),
        ),
    ]);
    let mut storage = storage_object(StorageKind::Defaults, definition, service_ids, context);
    let probe = item_wrapper(Value::Null, storage.clone(), 0);
    let base = ["data", "section_storage"];
    let at = |rest: &[&str]| {
        let full: Vec<&str> = base.iter().chain(rest.iter()).copied().collect();
        index_of(&probe, &full)
    };
    let definition_ref = at(&["pluginDefinition", "contextDefinitions", "view_mode"]);
    let definition_label_ref = at(&[
        "pluginDefinition",
        "contextDefinitions",
        "view_mode",
        "label",
    ]);
    let display_label_ref = at(&["context", "display", "contextDefinition", "label"]);
    if let (Some(n), Some(Value::Array(def))) = (
        display_label_ref,
        path_mut(
            &mut storage,
            &[
                "context",
                "display",
                "contextData",
                "definition",
                "definition",
            ],
        ),
    ) {
        def.insert("label", Value::ObjectReference(n));
    }
    if let Some(n) = definition_ref
        && let Some(v) = path_mut(&mut storage, &["context", "view_mode", "contextDefinition"])
    {
        *v = Value::ObjectReference(n);
    }
    if let (Some(n), Some(Value::Array(def))) = (
        definition_label_ref,
        path_mut(
            &mut storage,
            &[
                "context",
                "view_mode",
                "contextData",
                "definition",
                "definition",
            ],
        ),
    ) {
        def.insert("label", Value::ObjectReference(n));
    }
    storage
}

// Items ----------------------------------------------------------------------------

/// One tempstore item: the section storage object as read (or built) and
/// the item's metadata.
#[derive(Debug, Clone, PartialEq)]
pub struct LayoutItem {
    /// `owner` (PHP stores the user ID as a string).
    pub owner: Value,
    /// `updated` (request time of the last change).
    pub updated: i64,
    /// The section storage object.
    pub storage: Value,
}

impl LayoutItem {
    /// The storage plugin of the object.
    ///
    /// # Errors
    ///
    /// Not a section storage object.
    pub fn kind(&self) -> Result<StorageKind, TempstoreError> {
        match &self.storage {
            Value::Object(o) if o.class.as_str() == OVERRIDES_CLASS => Ok(StorageKind::Overrides),
            Value::Object(o) if o.class.as_str() == DEFAULTS_CLASS => Ok(StorageKind::Defaults),
            _ => Err(format("not a section storage")),
        }
    }

    fn sections_value(&self) -> Result<Option<&Value>, TempstoreError> {
        Ok(match self.kind()? {
            StorageKind::Overrides => path(
                &self.storage,
                &[
                    "context",
                    "entity",
                    "contextData",
                    "entity",
                    "values",
                    FIELD_NAME,
                ],
            )
            .and_then(|v| get(v, "x-default")),
            StorageKind::Defaults => path(
                &self.storage,
                &[
                    "context",
                    "display",
                    "contextData",
                    "entity",
                    "third_party_settings",
                    "layout_builder",
                    "sections",
                ],
            ),
        })
    }

    /// The sections (`getSections()`).
    ///
    /// # Errors
    ///
    /// Not a section storage object, or invalid sections.
    pub fn sections(&self) -> Result<Vec<Section>, TempstoreError> {
        let kind = self.kind()?;
        let Some(Value::Array(items)) = self.sections_value()? else {
            return Ok(Vec::new());
        };
        let mut out = Vec::new();
        for (_, item) in items.iter() {
            let section = match kind {
                StorageKind::Overrides => get(item, "section").unwrap_or(&Value::Null),
                StorageKind::Defaults => item,
            };
            out.push(Section::from_php(section)?);
        }
        Ok(out)
    }

    /// Replaces the sections (`insertSection()`, `removeSection()`, ...).
    ///
    /// # Errors
    ///
    /// Not a section storage object of the expected shape.
    pub fn set_sections(&mut self, sections: &[Section]) -> Result<(), TempstoreError> {
        match self.kind()? {
            StorageKind::Overrides => {
                let values = path_mut(
                    &mut self.storage,
                    &["context", "entity", "contextData", "entity", "values"],
                )
                .ok_or_else(|| format("overrides without entity values"))?;
                let Value::Array(values) = values else {
                    return Err(format("entity values are not an array"));
                };
                let mut wrapped = PhpArray::new();
                wrapped.insert("x-default", section_items(sections));
                values.insert(FIELD_NAME, Value::Array(wrapped));
            }
            StorageKind::Defaults => {
                let lb = path_mut(
                    &mut self.storage,
                    &[
                        "context",
                        "display",
                        "contextData",
                        "entity",
                        "third_party_settings",
                        "layout_builder",
                    ],
                )
                .ok_or_else(|| format("display without layout_builder settings"))?;
                let Value::Array(lb) = lb else {
                    return Err(format("layout_builder settings are not an array"));
                };
                lb.insert(
                    "sections",
                    list(sections.iter().map(Section::to_php).collect()),
                );
            }
        }
        Ok(())
    }

    /// The storage reference of the object (entity type, ID, view mode, the
    /// entity's language).
    ///
    /// # Errors
    ///
    /// Not a section storage object of the expected shape.
    pub fn storage_ref(&self) -> Result<StorageRef, TempstoreError> {
        match self.kind()? {
            StorageKind::Overrides => {
                let entity = path(
                    &self.storage,
                    &["context", "entity", "contextData", "entity"],
                )
                .ok_or_else(|| format("overrides without entity"))?;
                let id = text(path(entity, &["entityKeys", "id"]));
                let view_mode = text(path(
                    &self.storage,
                    &["context", "view_mode", "contextData", "value"],
                ));
                Ok(StorageRef::Overrides {
                    entity_type: text(get(entity, "entityTypeId")),
                    id: id.parse().map_err(|_| format("entity without ID"))?,
                    view_mode: if view_mode.is_empty() {
                        "default".to_owned()
                    } else {
                        view_mode
                    },
                    langcode: text(get(entity, "defaultLangcode")),
                })
            }
            StorageKind::Defaults => {
                let display = path(
                    &self.storage,
                    &["context", "display", "contextData", "entity"],
                )
                .ok_or_else(|| format("defaults without display"))?;
                Ok(StorageRef::Defaults {
                    entity_type: text(get(display, "targetEntityType")),
                    bundle: text(get(display, "bundle")),
                    view_mode: text(get(display, "mode")),
                })
            }
        }
    }

    /// The `stdClass` row value.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        serialize(&item_wrapper(
            self.owner.clone(),
            self.storage.clone(),
            self.updated,
        ))
    }

    /// Reads a row value.
    ///
    /// # Errors
    ///
    /// Not PHP serialized data of the allowed classes, or not a section
    /// storage item.
    pub fn decode(bytes: &[u8]) -> Result<Self, TempstoreError> {
        let opts = UnserializeOptions {
            allowlist: ClassAllowlist::new(ALLOWED_CLASSES.iter().copied()),
            ..UnserializeOptions::default()
        };
        let v = unserialize_with(bytes, &opts).map_err(|e| format(e.to_string()))?;
        let storage = path(&v, &["data", "section_storage"])
            .cloned()
            .ok_or_else(|| format("no section_storage"))?;
        let item = Self {
            owner: get(&v, "owner").cloned().unwrap_or(Value::Null),
            updated: match get(&v, "updated") {
                Some(Value::Int(i)) => *i,
                _ => 0,
            },
            storage,
        };
        item.kind()?;
        Ok(item)
    }
}

// The sample entity ----------------------------------------------------------------

/// The values of a sample entity row (`tempstore.shared.layout_builder.
/// sample_entity`, key `<entity type>.<bundle>`): `(field, PHP value)` of the
/// `x-default` translation, as `ContentEntityBase::__sleep()` wrote them.
///
/// # Errors
///
/// Not PHP serialized data of the allowed classes, or not an entity.
pub fn decode_sample_entity(bytes: &[u8]) -> Result<Vec<(String, Value)>, TempstoreError> {
    let opts = UnserializeOptions {
        allowlist: ClassAllowlist::new(ALLOWED_CLASSES.iter().copied()),
        ..UnserializeOptions::default()
    };
    let v = unserialize_with(bytes, &opts).map_err(|e| format(e.to_string()))?;
    let Some(Value::Array(values)) = path(&v, &["data", "values"]) else {
        return Err(format("sample entity without values"));
    };
    let mut out = Vec::new();
    for (k, field) in values.iter() {
        let name = String::from_utf8_lossy(&k.to_php_string()).into_owned();
        out.push((
            name,
            get(field, "x-default").cloned().unwrap_or(Value::Null),
        ));
    }
    Ok(out)
}

// The store ----------------------------------------------------------------------

/// `layout_builder.tempstore_repository` of one user: the shared tempstore
/// rows of layouts in PHP's format.
#[derive(Clone)]
pub struct LayoutTempstore {
    conn: Arc<Connection>,
    time: Arc<dyn TimeInterface>,
    lock: Arc<rupal_keyvalue::DatabaseLockBackend>,
    owner: Value,
    expire: i64,
}

impl std::fmt::Debug for LayoutTempstore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LayoutTempstore")
            .field("owner", &self.owner)
            .finish_non_exhaustive()
    }
}

async fn read_value(
    conn: &Connection,
    collection: &str,
    name: &str,
    now: i64,
) -> Result<Option<Vec<u8>>, TempstoreError> {
    let row = conn
        .fetch_field(
            "SELECT [value] FROM {key_value_expire} WHERE [collection] = :c AND [name] = :n AND [expire] > :now",
            &rupal_database::args![":c" => collection, ":n" => name, ":now" => now],
        )
        .await
        .map_err(db)?;
    Ok(match row {
        Some(DbValue::Bytes(b)) => Some(b),
        Some(DbValue::Str(s)) => Some(s.into_bytes()),
        _ => None,
    })
}

impl LayoutTempstore {
    /// The store of the user `uid` (PHP's owner is `(string) $uid`).
    #[must_use]
    pub fn new(
        conn: Arc<Connection>,
        time: Arc<dyn TimeInterface>,
        uid: u64,
        expire: Option<i64>,
    ) -> Self {
        Self {
            lock: Arc::new(rupal_keyvalue::DatabaseLockBackend::new(
                conn.clone(),
                time.clone(),
            )),
            conn,
            time,
            owner: Value::str(&uid.to_string()),
            expire: expire.unwrap_or(DEFAULT_EXPIRE),
        }
    }

    /// The store of a page request's user.
    #[must_use]
    pub fn for_request(services: &rupal_page::RequestServices, uid: u64) -> Self {
        Self::new(
            services.conn.clone(),
            services.time.clone(),
            uid,
            services.settings.tempstore_expire,
        )
    }

    /// `get()`: the stored item of a layout, `None` when there is none.
    ///
    /// # Errors
    ///
    /// A database error or a row Rupal cannot read.
    pub async fn get(&self, r: &StorageRef) -> Result<Option<LayoutItem>, TempstoreError> {
        match read_value(
            &self.conn,
            &r.collection(),
            &r.tempstore_key(),
            self.time.request_time(),
        )
        .await?
        {
            Some(bytes) => LayoutItem::decode(&bytes).map(Some),
            None => Ok(None),
        }
    }

    async fn acquire(&self, key: &str, what: &str) -> Result<(), TempstoreError> {
        if self.lock.acquire(key, 30.0).await.map_err(db)? {
            return Ok(());
        }
        self.lock.wait(key, 30).await.map_err(db)?;
        if self.lock.acquire(key, 30.0).await.map_err(db)? {
            return Ok(());
        }
        Err(TempstoreError::Lock(what.to_owned()))
    }

    async fn write(
        &self,
        collection: &str,
        key: &str,
        bytes: Vec<u8>,
    ) -> Result<(), TempstoreError> {
        self.acquire(
            key,
            &format!(
                "Couldn't acquire lock to update item '{key}' in '{collection}' temporary storage."
            ),
        )
        .await?;
        let mut q = self.conn.upsert("key_value_expire");
        q.keys(&["collection", "name"]);
        q.fields(&["collection", "name", "value", "expire"]);
        q.values(vec![
            DbValue::from(collection),
            DbValue::from(key),
            DbValue::Bytes(bytes),
            DbValue::Int(self.time.request_time() + self.expire),
        ]);
        let result = self.conn.execute_upsert(&q).await.map_err(db);
        self.lock.release(key).await.map_err(db)?;
        result.map(|_| ())
    }

    /// `set()`: stores the item with this user as owner and the request
    /// time.
    ///
    /// # Errors
    ///
    /// The lock could not be acquired, or a database error.
    pub async fn set(&self, r: &StorageRef, item: &mut LayoutItem) -> Result<(), TempstoreError> {
        item.owner = self.owner.clone();
        item.updated = self.time.request_time();
        self.write(&r.collection(), &r.tempstore_key(), item.encode())
            .await
    }

    /// `delete()`.
    ///
    /// # Errors
    ///
    /// The lock could not be acquired, or a database error.
    pub async fn delete(&self, r: &StorageRef) -> Result<(), TempstoreError> {
        let collection = r.collection();
        let key = r.tempstore_key();
        self.acquire(
            &key,
            &format!(
                "Couldn't acquire lock to delete item '{key}' from {collection} temporary storage."
            ),
        )
        .await?;
        let mut q = self.conn.delete("key_value_expire");
        q.condition("collection", collection.as_str(), "=")
            .condition("name", key.as_str(), "=");
        let result = self.conn.execute_delete(&q).await.map_err(db);
        self.lock.release(&key).await.map_err(db)?;
        result.map(|_| ())
    }

    /// The sample entity values of a bundle, when a row exists.
    ///
    /// # Errors
    ///
    /// A database error or a row Rupal cannot read.
    pub async fn sample_entity(
        &self,
        entity_type: &str,
        bundle: &str,
    ) -> Result<Option<Vec<(String, Value)>>, TempstoreError> {
        match read_value(
            &self.conn,
            SAMPLE_COLLECTION,
            &format!("{entity_type}.{bundle}"),
            self.time.request_time(),
        )
        .await?
        {
            Some(bytes) => decode_sample_entity(&bytes).map(Some),
            None => Ok(None),
        }
    }

    /// Stores a sample entity row (already serialized `Node`).
    ///
    /// # Errors
    ///
    /// The lock could not be acquired, or a database error.
    pub async fn set_sample_entity(
        &self,
        entity_type: &str,
        bundle: &str,
        entity: Value,
    ) -> Result<(), TempstoreError> {
        let item = object(
            "stdClass",
            vec![
                (ArrayKey::from("owner"), self.owner.clone()),
                (ArrayKey::from("data"), entity),
                (
                    ArrayKey::from("updated"),
                    Value::Int(self.time.request_time()),
                ),
            ],
        );
        self.write(
            SAMPLE_COLLECTION,
            &format!("{entity_type}.{bundle}"),
            serialize(&item),
        )
        .await
    }
}

/// The raw values of a loaded node in PHP's load order, read from its tables
/// (`node`, `node_revision`, `node_field_data` columns in table order, then
/// the dedicated tables of `dedicated` in field order: `(field, [columns])`).
///
/// # Errors
///
/// A database error.
pub async fn node_raw_values(
    conn: &Connection,
    nid: i64,
    dedicated: &[(String, Vec<String>)],
) -> Result<RawValues, TempstoreError> {
    let mut out: RawValues = Vec::new();
    let row_of = |rows: Vec<rupal_database::Row>| rows.into_iter().next();
    let base = conn
        .fetch_all(
            "SELECT * FROM {node} WHERE [nid] = :nid",
            &rupal_database::args![":nid" => nid],
        )
        .await
        .map_err(db)?;
    let Some(base) = row_of(base) else {
        return Err(format(format!("node {nid} not found")));
    };
    let vid = base.get("vid").and_then(DbValue::as_i64).unwrap_or(0);
    let push = |out: &mut RawValues, row: &rupal_database::Row| {
        for (name, value) in row.columns() {
            if out.iter().any(|(n, _)| n == name) {
                continue;
            }
            out.push((name.to_owned(), php_scalar(value)));
        }
    };
    push(&mut out, &base);
    let revision = conn
        .fetch_all(
            "SELECT * FROM {node_revision} WHERE [vid] = :vid",
            &rupal_database::args![":vid" => vid],
        )
        .await
        .map_err(db)?;
    if let Some(r) = row_of(revision) {
        push(&mut out, &r);
    }
    // `isDefaultRevision` (the revision is the default one: loaded by ID).
    out.push(("isDefaultRevision".to_owned(), Value::str("1")));
    let data = conn
        .fetch_all(
            "SELECT * FROM {node_field_data} WHERE [nid] = :nid AND [default_langcode] = 1",
            &rupal_database::args![":nid" => nid],
        )
        .await
        .map_err(db)?;
    if let Some(r) = row_of(data) {
        push(&mut out, &r);
    }
    for (field, columns) in dedicated {
        let sql = format!(
            "SELECT * FROM {{node__{field}}} WHERE [entity_id] = :nid AND [deleted] = 0 ORDER BY [delta]"
        );
        let rows = conn
            .fetch_all(&sql, &rupal_database::args![":nid" => nid])
            .await
            .map_err(db)?;
        if rows.is_empty() {
            continue;
        }
        let mut items = PhpArray::new();
        for row in &rows {
            let mut item = PhpArray::new();
            for c in columns {
                let col = format!("{field}_{c}");
                let v = row.get(&col).map_or(Value::Null, php_scalar);
                if field == FIELD_NAME && c == "section" {
                    // The `section` column is unserialized on load.
                    let bytes = match row.get(&col) {
                        Some(DbValue::Bytes(b)) => b.clone(),
                        Some(DbValue::Str(s)) => s.clone().into_bytes(),
                        _ => Vec::new(),
                    };
                    item.insert(c.as_str(), Section::unserialize(&bytes)?.to_php());
                    continue;
                }
                item.insert(c.as_str(), v);
            }
            items.push(Value::Array(item));
        }
        out.push((field.clone(), Value::Array(items)));
    }
    Ok(out)
}

/// A database value as PHP's PDO returns it (strings, NULL).
fn php_scalar(v: &DbValue) -> Value {
    match v {
        DbValue::Null => Value::Null,
        DbValue::Bytes(b) => Value::String(b.clone()),
        other => other
            .to_php_string()
            .map_or(Value::Null, |s| Value::str(&s)),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> Vec<u8> {
        std::fs::read(format!(
            "{}/tests/fixtures/tempstore/{name}",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap()
    }

    #[test]
    fn php_rows_round_trip_byte_for_byte() {
        for name in [
            "section_storage.overrides--node.1.default.en.ser",
            "section_storage.defaults--node.article.default.ser",
        ] {
            let bytes = fixture(name);
            let item = LayoutItem::decode(&bytes).unwrap();
            assert_eq!(item.encode(), bytes, "{name}");
            let sections = item.sections().unwrap();
            assert_eq!(sections.len(), 1, "{name}");
            let mut again = item.clone();
            again.set_sections(&sections).unwrap();
            assert_eq!(again.encode(), bytes, "{name} after set_sections");
        }
    }

    #[test]
    fn storage_refs_of_php_rows() {
        let o = LayoutItem::decode(&fixture("section_storage.overrides--node.1.default.en.ser"))
            .unwrap();
        let r = o.storage_ref().unwrap();
        assert_eq!(r.tempstore_key(), "node.1.default.en");
        assert_eq!(r.storage_id(), "node.1");
        let d = LayoutItem::decode(&fixture(
            "section_storage.defaults--node.article.default.ser",
        ))
        .unwrap();
        assert_eq!(
            d.storage_ref().unwrap().tempstore_key(),
            "node.article.default"
        );
    }

    /// Rebuilds PHP's rows from their own parts: the node's raw values and
    /// the display's config.
    #[test]
    fn new_rows_are_php_rows() {
        let bytes = fixture("section_storage.overrides--node.1.default.en.ser");
        let item = LayoutItem::decode(&bytes).unwrap();
        let Some(Value::Array(values)) = path(
            &item.storage,
            &["context", "entity", "contextData", "entity", "values"],
        ) else {
            panic!("no values");
        };
        let mut raw: RawValues = Vec::new();
        for (k, v) in values.iter() {
            let name = String::from_utf8_lossy(&k.to_php_string()).into_owned();
            let v = get(v, "x-default").cloned().unwrap();
            let v = if name == "revision_log" {
                Value::Null
            } else {
                v
            };
            raw.push((name, v));
        }
        let storage = new_overrides(
            &OverrideEntity {
                values: raw,
                menu_ui: true,
            },
            "default",
            &item.sections().unwrap(),
        );
        let built = LayoutItem {
            owner: item.owner.clone(),
            updated: item.updated,
            storage,
        };
        assert_eq!(
            String::from_utf8_lossy(&built.encode()),
            String::from_utf8_lossy(&bytes)
        );

        let bytes = fixture("section_storage.defaults--node.article.default.ser");
        let item = LayoutItem::decode(&bytes).unwrap();
        let display = path(
            &item.storage,
            &["context", "display", "contextData", "entity"],
        )
        .unwrap();
        let mut config = PhpArray::new();
        for k in [
            "uuid",
            "langcode",
            "status",
            "dependencies",
            "third_party_settings",
            "id",
            "targetEntityType",
            "bundle",
            "mode",
            "content",
            "hidden",
        ] {
            config.insert(k, get(display, k).cloned().unwrap());
        }
        let storage = new_defaults(&config, &item.sections().unwrap());
        let built = LayoutItem {
            owner: item.owner.clone(),
            updated: item.updated,
            storage,
        };
        assert_eq!(
            String::from_utf8_lossy(&built.encode()),
            String::from_utf8_lossy(&bytes)
        );
    }

    #[test]
    fn sample_entity_values() {
        let values = decode_sample_entity(&fixture("sample_entity--node.article.ser")).unwrap();
        assert!(values.iter().any(|(n, _)| n == "title"));
        assert!(values.iter().any(|(n, _)| n == "body"));
    }
}
