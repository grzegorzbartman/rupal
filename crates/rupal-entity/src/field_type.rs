//! The field type registry of the Entity API: for each field type its
//! default settings, its property definitions (`propertyDefinitions()`),
//! its schema columns (`schema()`), its main property and its constraints.
//!
//! Core field types (`Drupal\Core\Field\Plugin\Field\FieldType`) and the
//! field types of the core modules that the reference site has (`text`,
//! `file`, `image`, `link`, `path`). A field type also registers its
//! `field_item:<id>` data type, so TypedData knows its constraints and
//! whether it provides options.

use rupal_php_compat::{PhpArray, Value};
use rupal_typed_data::{DataDefinition, DataTypeInfo, DataTypeKind};

use crate::php_values::{arr, b, empty, i, list, map, s};

/// The settings and labels a field type needs to build its definitions.
#[derive(Debug, Clone, Copy)]
pub struct FieldTypeContext<'a> {
    /// The merged settings (`getSettings()`).
    pub settings: &'a PhpArray,
    /// The field label (`getLabel()`), for messages.
    pub label: Option<&'a str>,
}

impl FieldTypeContext<'_> {
    fn setting(&self, key: &str) -> Option<&Value> {
        self.settings.get(key)
    }

    fn setting_str(&self, key: &str) -> &str {
        self.setting(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
    }
}

/// The `description` of a field type attribute: one text or a list of
/// lines (the field UI shows lines as a list).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldTypeDescription {
    /// No description.
    None,
    /// One text.
    Text(&'static str),
    /// A list of lines.
    Lines(&'static [&'static str]),
}

/// One field type: the attribute (`#[FieldType(...)]`) and the static
/// methods of its item class.
#[derive(Debug)]
pub struct FieldTypeInfo {
    /// The plugin ID.
    pub id: &'static str,
    /// The module.
    pub provider: &'static str,
    /// `label`
    pub label: &'static str,
    /// `description`
    pub description: FieldTypeDescription,
    /// `category`
    pub category: &'static str,
    /// `weight`
    pub weight: i32,
    /// `default_widget`
    pub default_widget: Option<&'static str>,
    /// `default_formatter`
    pub default_formatter: Option<&'static str>,
    /// `no_ui`
    pub no_ui: bool,
    /// `list_class` (PHP class name, as the definition has it).
    pub list_class: &'static str,
    /// `cardinality` (fixed cardinality of the type, for example `layout_section`).
    pub cardinality: Option<i64>,
    /// `column_groups`
    pub column_groups: fn() -> PhpArray,
    /// `defaultStorageSettings()`.
    pub storage_settings: fn() -> PhpArray,
    /// `defaultFieldSettings()`.
    pub field_settings: fn() -> PhpArray,
    /// `propertyDefinitions()`.
    pub properties: fn(FieldTypeContext<'_>) -> Vec<(String, DataDefinition)>,
    /// `schema()['columns']`.
    pub columns: fn(FieldTypeContext<'_>) -> PhpArray,
    /// `schema()['indexes']`.
    pub indexes: fn(FieldTypeContext<'_>) -> PhpArray,
    /// `schema()['unique keys']`.
    pub unique_keys: fn(FieldTypeContext<'_>) -> PhpArray,
    /// `schema()['foreign keys']`.
    pub foreign_keys: fn(FieldTypeContext<'_>) -> PhpArray,
    /// `mainPropertyName()` (`None` for `map`).
    pub main_property: Option<&'static str>,
    /// The `constraints` of the field type attribute.
    pub constraints: fn() -> PhpArray,
    /// The item class implements `OptionsProviderInterface`.
    pub options_provider: bool,
    /// Constraints that the item class adds in `getConstraints()`.
    pub item_class_constraints: fn(FieldTypeContext<'_>) -> Vec<(String, Value)>,
}

/// Field types are equal when their plugin IDs and modules are equal (the
/// registry has one entry per ID).
impl PartialEq for FieldTypeInfo {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id && self.provider == other.provider
    }
}

impl Eq for FieldTypeInfo {}

impl FieldTypeInfo {
    /// `schema()` with the defaults of `FieldStorageConfig::getSchema()`:
    /// `columns`, `unique keys`, `indexes`, `foreign keys`.
    #[must_use]
    pub fn schema(&self, ctx: FieldTypeContext<'_>) -> PhpArray {
        let mut out = PhpArray::new();
        out.insert("columns", Value::Array((self.columns)(ctx)));
        out.insert("unique keys", Value::Array((self.unique_keys)(ctx)));
        out.insert("indexes", Value::Array((self.indexes)(ctx)));
        out.insert("foreign keys", Value::Array((self.foreign_keys)(ctx)));
        out
    }
}

fn none() -> PhpArray {
    PhpArray::new()
}

fn no_class_constraints(_: FieldTypeContext<'_>) -> Vec<(String, Value)> {
    Vec::new()
}

fn prop(name: &str, def: DataDefinition) -> (String, DataDefinition) {
    (name.to_owned(), def)
}

fn complex_value(constraint: &str, options: Value) -> (String, Value) {
    (
        "ComplexData".to_owned(),
        map(&[(
            "properties",
            map(&[("value", map(&[(constraint, options)]))]),
        )]),
    )
}

// ---- string, string_long, uuid, password ---------------------------------

fn string_storage() -> PhpArray {
    arr(&[
        ("max_length", i(255)),
        ("is_ascii", b(false)),
        ("case_sensitive", b(false)),
    ])
}

fn string_long_storage() -> PhpArray {
    arr(&[("case_sensitive", b(false))])
}

fn uuid_storage() -> PhpArray {
    arr(&[
        ("max_length", i(128)),
        ("is_ascii", b(true)),
        ("case_sensitive", b(false)),
    ])
}

fn text_value(label: &str, ctx: FieldTypeContext<'_>) -> DataDefinition {
    DataDefinition::create("string")
        .label(label)
        .setting(
            "case_sensitive",
            ctx.setting("case_sensitive").cloned().unwrap_or(b(false)),
        )
        .required(true)
}

fn string_properties(ctx: FieldTypeContext<'_>) -> Vec<(String, DataDefinition)> {
    vec![prop("value", text_value("Text value", ctx))]
}

fn string_columns(ctx: FieldTypeContext<'_>) -> PhpArray {
    let ascii = ctx
        .setting("is_ascii")
        .is_some_and(rupal_typed_data::php::to_bool);
    let length = ctx.setting("max_length").cloned().unwrap_or(i(255));
    let binary = ctx.setting("case_sensitive").cloned().unwrap_or(b(false));
    arr(&[(
        "value",
        map(&[
            ("type", s(if ascii { "varchar_ascii" } else { "varchar" })),
            ("length", length),
            ("binary", binary),
        ]),
    )])
}

/// `StringLongItem::schema()`: case-sensitive text is a blob.
fn string_long_columns(ctx: FieldTypeContext<'_>) -> PhpArray {
    let binary = ctx
        .setting("case_sensitive")
        .is_some_and(rupal_typed_data::php::to_bool);
    arr(&[(
        "value",
        map(&[
            ("type", s(if binary { "blob" } else { "text" })),
            ("size", s("big")),
        ]),
    )])
}

fn string_constraints(ctx: FieldTypeContext<'_>) -> Vec<(String, Value)> {
    let Some(max) = ctx
        .setting("max_length")
        .filter(|v| rupal_typed_data::php::to_bool(v))
    else {
        return Vec::new();
    };
    let mut options = vec![("max", max.clone())];
    if let Some(label) = ctx.label.filter(|l| !l.is_empty()) {
        let message = rupal_typed_data::php::translate(
            "%name: may not be longer than @max characters.",
            &[
                ("%name", label.to_owned()),
                (
                    "@max",
                    rupal_typed_data::php::to_string(max).unwrap_or_default(),
                ),
            ],
            None,
        );
        options.push(("maxMessage", s(&message)));
    }
    vec![complex_value("Length", map(&options))]
}

fn password_properties(ctx: FieldTypeContext<'_>) -> Vec<(String, DataDefinition)> {
    let _ = ctx;
    vec![
        prop(
            "value",
            DataDefinition::create("string")
                .label("The hashed password")
                .setting("case_sensitive", b(true)),
        ),
        prop(
            "existing",
            DataDefinition::create("string").label("Existing password"),
        ),
        prop(
            "pre_hashed",
            DataDefinition::create("boolean").label("Determines if a password needs hashing"),
        ),
    ]
}

// ---- integer, boolean, timestamps ----------------------------------------

fn integer_storage() -> PhpArray {
    arr(&[("unsigned", b(false)), ("size", s("normal"))])
}

fn integer_field() -> PhpArray {
    arr(&[
        ("min", s("")),
        ("max", s("")),
        ("prefix", s("")),
        ("suffix", s("")),
    ])
}

fn integer_properties(_: FieldTypeContext<'_>) -> Vec<(String, DataDefinition)> {
    vec![prop(
        "value",
        DataDefinition::create("integer")
            .label("Integer value")
            .required(true),
    )]
}

fn integer_columns(ctx: FieldTypeContext<'_>) -> PhpArray {
    arr(&[(
        "value",
        map(&[
            ("type", s("int")),
            (
                "unsigned",
                ctx.setting("unsigned").cloned().unwrap_or(Value::Null),
            ),
            ("size", ctx.setting("size").cloned().unwrap_or(Value::Null)),
        ]),
    )])
}

fn integer_constraints(ctx: FieldTypeContext<'_>) -> Vec<(String, Value)> {
    use rupal_typed_data::php::{to_bool, to_string, translate};
    let label = ctx.label.unwrap_or_default().to_owned();
    let mut out = Vec::new();
    let set = |key: &str| {
        ctx.setting(key)
            .filter(|v| !matches!(v, Value::Null) && !matches!(v, Value::String(x) if x.is_empty()))
            .cloned()
    };
    if let Some(min) = set("min") {
        let message = translate(
            "%name: the value may be no less than %min.",
            &[
                ("%name", label.clone()),
                ("%min", to_string(&min).unwrap_or_default()),
            ],
            None,
        );
        out.push(complex_value(
            "Range",
            map(&[("min", min), ("minMessage", s(&message))]),
        ));
    }
    if let Some(max) = set("max") {
        let message = translate(
            "%name: the value may be no greater than %max.",
            &[
                ("%name", label.clone()),
                ("%max", to_string(&max).unwrap_or_default()),
            ],
            None,
        );
        out.push(complex_value(
            "Range",
            map(&[("max", max), ("maxMessage", s(&message))]),
        ));
    }
    if ctx.setting("unsigned").is_some_and(to_bool) {
        let message = translate(
            "%name: The integer must be larger or equal to %min.",
            &[("%name", label), ("%min", "0".into())],
            None,
        );
        out.push(complex_value(
            "Range",
            map(&[("min", i(0)), ("minMessage", s(&message))]),
        ));
    }
    out
}

fn boolean_field() -> PhpArray {
    arr(&[("on_label", s("On")), ("off_label", s("Off"))])
}

fn boolean_properties(_: FieldTypeContext<'_>) -> Vec<(String, DataDefinition)> {
    vec![prop(
        "value",
        DataDefinition::create("boolean")
            .label("Boolean value")
            .required(true),
    )]
}

fn tiny_int_columns(_: FieldTypeContext<'_>) -> PhpArray {
    arr(&[("value", map(&[("type", s("int")), ("size", s("tiny"))]))])
}

fn timestamp_properties(_: FieldTypeContext<'_>) -> Vec<(String, DataDefinition)> {
    vec![prop(
        "value",
        DataDefinition::create("timestamp")
            .label("Timestamp value")
            .required(true),
    )]
}

fn int_columns(_: FieldTypeContext<'_>) -> PhpArray {
    arr(&[("value", map(&[("type", s("int"))]))])
}

fn timestamp_type_constraints() -> PhpArray {
    arr(&[(
        "ComplexData",
        map(&[(
            "properties",
            map(&[(
                "value",
                map(&[(
                    "Range",
                    map(&[("min", s("-2147483648")), ("max", s("2147483648"))]),
                )]),
            )]),
        )]),
    )])
}

fn uuid_type_constraints() -> PhpArray {
    arr(&[(
        "ComplexData",
        map(&[("properties", map(&[("value", map(&[("Uuid", empty())]))]))]),
    )])
}

// ---- language, email, uri -------------------------------------------------

fn language_properties(_: FieldTypeContext<'_>) -> Vec<(String, DataDefinition)> {
    vec![
        prop(
            "value",
            DataDefinition::create("string")
                .label("Language code")
                .required(true),
        ),
        prop(
            "language",
            DataDefinition::create("language_reference")
                .label("Language object")
                .computed(true)
                .read_only(false)
                .internal(true),
        ),
    ]
}

fn language_columns(_: FieldTypeContext<'_>) -> PhpArray {
    arr(&[(
        "value",
        map(&[("type", s("varchar_ascii")), ("length", i(12))]),
    )])
}

fn language_type_constraints() -> PhpArray {
    arr(&[(
        "ComplexData",
        map(&[(
            "properties",
            map(&[("value", map(&[("Length", map(&[("max", i(12))]))]))]),
        )]),
    )])
}

fn email_properties(_: FieldTypeContext<'_>) -> Vec<(String, DataDefinition)> {
    vec![prop(
        "value",
        DataDefinition::create("email")
            .label("Email")
            .required(true),
    )]
}

fn email_columns(_: FieldTypeContext<'_>) -> PhpArray {
    arr(&[("value", map(&[("type", s("varchar")), ("length", i(254))]))])
}

fn email_constraints(ctx: FieldTypeContext<'_>) -> Vec<(String, Value)> {
    let message = rupal_typed_data::php::translate(
        "%name: the email address can not be longer than @max characters.",
        &[
            ("%name", ctx.label.unwrap_or_default().to_owned()),
            ("@max", "254".into()),
        ],
        None,
    );
    vec![complex_value(
        "Length",
        map(&[("max", i(254)), ("maxMessage", s(&message))]),
    )]
}

fn file_uri_storage() -> PhpArray {
    arr(&[("max_length", i(2048)), ("case_sensitive", b(false))])
}

fn file_uri_properties(ctx: FieldTypeContext<'_>) -> Vec<(String, DataDefinition)> {
    vec![
        prop(
            "value",
            DataDefinition::create("uri")
                .label("URI value")
                .setting(
                    "case_sensitive",
                    ctx.setting("case_sensitive").cloned().unwrap_or(b(false)),
                )
                .required(true),
        ),
        prop(
            "url",
            DataDefinition::create("string")
                .label("Root-relative file URL")
                .computed(true)
                .read_only(true),
        ),
    ]
}

fn file_uri_columns(ctx: FieldTypeContext<'_>) -> PhpArray {
    arr(&[(
        "value",
        map(&[
            ("type", s("varchar")),
            (
                "length",
                ctx.setting("max_length").cloned().unwrap_or(i(2048)),
            ),
            (
                "binary",
                ctx.setting("case_sensitive").cloned().unwrap_or(b(false)),
            ),
        ]),
    )])
}

// ---- entity_reference, image ----------------------------------------------

fn entity_reference_storage() -> PhpArray {
    arr(&[("target_type", s("node"))])
}

fn entity_reference_field() -> PhpArray {
    arr(&[("handler", s("default")), ("handler_settings", empty())])
}

/// The content entity types whose IDs are integers. Other target types are
/// config entities with string IDs; bundle entity types have 32 characters.
/// `workspace` is a content entity type with a string ID.
fn target_id_is_int(target_type: &str) -> bool {
    crate::entity_type::entity_type(target_type).is_some() && target_type != "workspace"
}

fn target_is_bundle_entity(target_type: &str) -> bool {
    crate::entity_type::entity_types()
        .iter()
        .any(|t| t.bundle_entity_type == Some(target_type))
}

fn target_type_label(target_type: &str) -> (&'static str, &'static str) {
    // (target_id label, entity label) of EntityReferenceItem::propertyDefinitions().
    match target_type {
        "user" => ("User ID", "User"),
        "node" => ("Content ID", "Content"),
        "node_type" => ("Content type ID", "Content type"),
        "taxonomy_term" => ("Taxonomy term ID", "Taxonomy term"),
        "taxonomy_vocabulary" => ("Taxonomy vocabulary ID", "Taxonomy vocabulary"),
        "block_content_type" => ("Block type ID", "Block type"),
        "user_role" => ("Role ID", "Role"),
        "file" => ("File ID", "File"),
        "menu" => ("Menu ID", "Menu"),
        "comment" => ("Comment ID", "Comment"),
        "comment_type" => ("Comment type ID", "Comment type"),
        "media" => ("Media ID", "Media"),
        "media_type" => ("Media type ID", "Media type"),
        "workflow" => ("Workflow ID", "Workflow"),
        "workspace" => ("Workspace ID", "Workspace"),
        _ => ("ID", "Entity"),
    }
}

fn entity_reference_properties(ctx: FieldTypeContext<'_>) -> Vec<(String, DataDefinition)> {
    let target = ctx.setting_str("target_type");
    let (id_label, entity_label) = target_type_label(target);
    let target_id = if target_id_is_int(target) {
        DataDefinition::reference_target("integer")
            .label(id_label)
            .setting("unsigned", b(true))
    } else {
        DataDefinition::reference_target("string").label(id_label)
    };
    vec![
        prop("target_id", target_id.required(true)),
        prop(
            "entity",
            DataDefinition::create("entity_reference")
                .label(entity_label)
                .computed(true)
                .read_only(false)
                .internal(true)
                .constraint("EntityType", map(&[("type", s(target))])),
        ),
    ]
}

fn entity_reference_columns(ctx: FieldTypeContext<'_>) -> PhpArray {
    let target = ctx.setting_str("target_type");
    let column = if target_id_is_int(target) {
        map(&[
            ("description", s("The ID of the target entity.")),
            ("type", s("int")),
            ("unsigned", b(true)),
        ])
    } else {
        let length = if target_is_bundle_entity(target) {
            32
        } else {
            255
        };
        map(&[
            ("description", s("The ID of the target entity.")),
            ("type", s("varchar_ascii")),
            ("length", i(length)),
        ])
    };
    arr(&[("target_id", column)])
}

fn default_image() -> Value {
    map(&[
        ("uuid", Value::Null),
        ("alt", s("")),
        ("title", s("")),
        ("width", Value::Null),
        ("height", Value::Null),
    ])
}

fn image_storage() -> PhpArray {
    arr(&[
        ("default_image", default_image()),
        ("display_default", b(true)),
        ("target_type", s("file")),
        ("display_field", b(false)),
        ("uri_scheme", s("public")),
    ])
}

fn image_field() -> PhpArray {
    arr(&[
        ("file_extensions", s("png gif jpg jpeg webp")),
        ("alt_field", i(1)),
        ("alt_field_required", i(1)),
        ("title_field", i(0)),
        ("title_field_required", i(0)),
        ("max_resolution", s("")),
        ("min_resolution", s("")),
        ("default_image", default_image()),
        ("file_directory", s("[date:custom:Y]-[date:custom:m]")),
        ("max_filesize", s("")),
        ("handler", s("default")),
        ("handler_settings", empty()),
    ])
}

fn image_properties(_: FieldTypeContext<'_>) -> Vec<(String, DataDefinition)> {
    vec![
        prop(
            "target_id",
            DataDefinition::reference_target("integer")
                .label("File ID")
                .setting("unsigned", b(true))
                .required(true),
        ),
        prop(
            "entity",
            DataDefinition::create("entity_reference")
                .label("File")
                .computed(true)
                .read_only(false)
                .internal(true)
                .constraint("EntityType", map(&[("type", s("file"))])),
        ),
        prop(
            "alt",
            DataDefinition::create("string").label("Alternative text"),
        ),
        prop("title", DataDefinition::create("string").label("Title")),
        prop("width", DataDefinition::create("integer").label("Width")),
        prop("height", DataDefinition::create("integer").label("Height")),
    ]
}

fn image_columns(_: FieldTypeContext<'_>) -> PhpArray {
    let int = |d: &str| {
        map(&[
            ("description", s(d)),
            ("type", s("int")),
            ("unsigned", b(true)),
        ])
    };
    let varchar = |d: &str, l: i64| {
        map(&[
            ("description", s(d)),
            ("type", s("varchar")),
            ("length", i(l)),
        ])
    };
    arr(&[
        ("target_id", int("The ID of the file entity.")),
        (
            "alt",
            varchar(
                "Alternative image text, for the image's 'alt' attribute.",
                512,
            ),
        ),
        (
            "title",
            varchar("Image title text, for the image's 'title' attribute.", 1024),
        ),
        ("width", int("The width of the image in pixels.")),
        ("height", int("The height of the image in pixels.")),
    ])
}

fn image_type_constraints() -> PhpArray {
    arr(&[("ReferenceAccess", empty()), ("FileValidation", empty())])
}

// ---- text_long, link, path -------------------------------------------------

fn text_long_field() -> PhpArray {
    arr(&[("allowed_formats", empty())])
}

fn text_properties(ctx: FieldTypeContext<'_>) -> Vec<(String, DataDefinition)> {
    let allowed = ctx
        .setting("allowed_formats")
        .cloned()
        .unwrap_or(Value::Null);
    vec![
        prop(
            "value",
            DataDefinition::create("string")
                .label("Text")
                .required(true),
        ),
        prop(
            "format",
            DataDefinition::create("filter_format")
                .label("Text format")
                .setting("allowed_formats", allowed),
        ),
        prop(
            "processed",
            DataDefinition::create("string")
                .label("Processed text")
                .computed(true)
                .read_only(true)
                .setting("text source", s("value")),
        ),
    ]
}

fn text_long_columns(_: FieldTypeContext<'_>) -> PhpArray {
    arr(&[
        ("value", map(&[("type", s("text")), ("size", s("big"))])),
        (
            "format",
            map(&[("type", s("varchar_ascii")), ("length", i(255))]),
        ),
    ])
}

fn link_field() -> PhpArray {
    arr(&[("title", i(1)), ("link_type", i(17))])
}

fn link_properties(_: FieldTypeContext<'_>) -> Vec<(String, DataDefinition)> {
    vec![
        prop("uri", DataDefinition::create("uri").label("URI")),
        prop(
            "resolvable_uri",
            DataDefinition::create("resolvable_uri")
                .label("Resolvable URI")
                .computed(true)
                .read_only(true),
        ),
        prop("title", DataDefinition::create("string").label("Link text")),
        prop("options", DataDefinition::map().label("Options")),
    ]
}

fn link_columns(_: FieldTypeContext<'_>) -> PhpArray {
    arr(&[
        (
            "uri",
            map(&[
                ("description", s("The URI of the link.")),
                ("type", s("varchar")),
                ("length", i(2048)),
            ]),
        ),
        (
            "title",
            map(&[
                ("description", s("The link text.")),
                ("type", s("varchar")),
                ("length", i(255)),
            ]),
        ),
        (
            "options",
            map(&[
                (
                    "description",
                    s("Serialized array of options for the link."),
                ),
                ("type", s("blob")),
                ("size", s("big")),
                ("serialize", b(true)),
            ]),
        ),
    ])
}

fn link_type_constraints() -> PhpArray {
    arr(&[
        ("LinkType", empty()),
        ("LinkAccess", empty()),
        ("LinkExternalProtocols", empty()),
        ("LinkNotExistingInternal", empty()),
        ("LinkTitleRequired", empty()),
    ])
}

fn path_properties(_: FieldTypeContext<'_>) -> Vec<(String, DataDefinition)> {
    vec![
        prop(
            "alias",
            DataDefinition::create("string").label("Path alias"),
        ),
        prop("pid", DataDefinition::create("integer").label("Path id")),
        prop(
            "langcode",
            DataDefinition::create("string").label("Language Code"),
        ),
    ]
}

fn no_columns(_: FieldTypeContext<'_>) -> PhpArray {
    PhpArray::new()
}

fn path_type_constraints() -> PhpArray {
    arr(&[("PathAlias", empty())])
}

// ---- comment (modules/comment, CommentItem) -----

fn comment_storage() -> PhpArray {
    arr(&[("comment_type", s(""))])
}

fn comment_field() -> PhpArray {
    arr(&[
        ("default_mode", i(1)),
        ("per_page", i(50)),
        ("form_location", i(1)),
        ("anonymous", i(0)),
        ("preview", i(1)),
    ])
}

fn comment_properties(_: FieldTypeContext<'_>) -> Vec<(String, DataDefinition)> {
    vec![
        prop(
            "status",
            DataDefinition::create("integer")
                .label("Comment status")
                .required(true),
        ),
        prop(
            "cid",
            DataDefinition::create("integer").label("Last comment ID"),
        ),
        prop(
            "last_comment_timestamp",
            DataDefinition::create("integer")
                .label("Last comment timestamp")
                .description("The time that the last comment was created."),
        ),
        prop(
            "last_comment_name",
            DataDefinition::create("string")
                .label("Last comment name")
                .description("The name of the user posting the last comment."),
        ),
        prop(
            "last_comment_uid",
            DataDefinition::create("integer").label("Last comment user ID"),
        ),
        prop(
            "comment_count",
            DataDefinition::create("integer")
                .label("Number of comments")
                .description("The number of comments."),
        ),
    ]
}

fn comment_columns(_: FieldTypeContext<'_>) -> PhpArray {
    arr(&[(
        "status",
        map(&[
            (
                "description",
                s(
                    "Whether comments are allowed on this entity: 0 = no, 1 = closed (read only), 2 = open (read/write).",
                ),
            ),
            ("type", s("int")),
            ("default", i(0)),
        ]),
    )])
}

// ---- datetime, numbers, lists, file, text, uri, map, layout_section -----

fn datetime_storage() -> PhpArray {
    arr(&[("datetime_type", s("datetime"))])
}

fn datetime_properties(_: FieldTypeContext<'_>) -> Vec<(String, DataDefinition)> {
    vec![
        prop(
            "value",
            DataDefinition::create("datetime_iso8601")
                .label("Date value")
                .required(true),
        ),
        prop(
            "date",
            DataDefinition::create("any")
                .label("Computed date")
                .computed(true)
                .read_only(true)
                .internal(true)
                .setting("date source", s("value")),
        ),
    ]
}

fn datetime_columns(_: FieldTypeContext<'_>) -> PhpArray {
    arr(&[(
        "value",
        map(&[
            ("description", s("The date value.")),
            ("type", s("varchar")),
            ("length", i(20)),
        ]),
    )])
}

fn datetime_type_constraints() -> PhpArray {
    arr(&[("DateTimeFormat", empty())])
}

// ---- daterange (datetime_range, `DateRangeItem extends DateTimeItem`) ----

fn daterange_properties(_: FieldTypeContext<'_>) -> Vec<(String, DataDefinition)> {
    let computed = |label: &str, description: &str, source: &str| {
        DataDefinition::create("any")
            .label(label)
            .description(description)
            .computed(true)
            .read_only(true)
            .internal(true)
            .setting("date source", s(source))
    };
    vec![
        prop(
            "value",
            DataDefinition::create("datetime_iso8601")
                .label("Start date value")
                .required(true),
        ),
        prop(
            "start_date",
            computed(
                "Computed start date",
                "The computed start DateTime object.",
                "value",
            ),
        ),
        prop(
            "end_value",
            DataDefinition::create("datetime_iso8601")
                .label("End date value")
                .required(true),
        ),
        prop(
            "end_date",
            computed(
                "Computed end date",
                "The computed end DateTime object.",
                "end_value",
            ),
        ),
    ]
}

/// `DateRangeItem::schema()`: the datetime column as `value` (start) and
/// `end_value`, each indexed.
fn daterange_columns(_: FieldTypeContext<'_>) -> PhpArray {
    let column = |description: &str| {
        map(&[
            ("description", s(description)),
            ("type", s("varchar")),
            ("length", i(20)),
        ])
    };
    arr(&[
        ("value", column("The start date value.")),
        ("end_value", column("The end date value.")),
    ])
}

fn daterange_indexes(_: FieldTypeContext<'_>) -> PhpArray {
    arr(&[
        ("value", list(&[s("value")])),
        ("end_value", list(&[s("end_value")])),
    ])
}

fn decimal_storage() -> PhpArray {
    arr(&[("precision", i(10)), ("scale", i(2))])
}

fn decimal_properties(_: FieldTypeContext<'_>) -> Vec<(String, DataDefinition)> {
    vec![prop(
        "value",
        DataDefinition::create("decimal")
            .label("Decimal value")
            .required(true),
    )]
}

fn decimal_columns(ctx: FieldTypeContext<'_>) -> PhpArray {
    arr(&[(
        "value",
        map(&[
            ("type", s("numeric")),
            (
                "precision",
                ctx.setting("precision").cloned().unwrap_or(Value::Null),
            ),
            (
                "scale",
                ctx.setting("scale").cloned().unwrap_or(Value::Null),
            ),
        ]),
    )])
}

fn float_properties(_: FieldTypeContext<'_>) -> Vec<(String, DataDefinition)> {
    vec![prop(
        "value",
        DataDefinition::create("float")
            .label("Float")
            .required(true),
    )]
}

fn float_columns(_: FieldTypeContext<'_>) -> PhpArray {
    arr(&[("value", map(&[("type", s("float"))]))])
}

/// `NumericItemBase::getConstraints()`: `min` and `max` field settings.
fn numeric_constraints(ctx: FieldTypeContext<'_>) -> Vec<(String, Value)> {
    let mut out = integer_constraints(FieldTypeContext {
        settings: ctx.settings,
        label: ctx.label,
    });
    // IntegerItem adds the `unsigned` range; numeric types have no such setting.
    out.truncate(
        usize::from(set_setting(ctx, "min").is_some())
            + usize::from(set_setting(ctx, "max").is_some()),
    );
    out
}

fn set_setting(ctx: FieldTypeContext<'_>, key: &str) -> Option<Value> {
    ctx.setting(key)
        .filter(|v| !matches!(v, Value::Null) && !matches!(v, Value::String(x) if x.is_empty()))
        .cloned()
}

fn list_storage() -> PhpArray {
    arr(&[
        ("allowed_values", empty()),
        ("allowed_values_function", s("")),
    ])
}

fn list_integer_properties(_: FieldTypeContext<'_>) -> Vec<(String, DataDefinition)> {
    vec![prop(
        "value",
        DataDefinition::create("integer")
            .label("Integer value")
            .required(true),
    )]
}

fn list_float_properties(_: FieldTypeContext<'_>) -> Vec<(String, DataDefinition)> {
    vec![prop(
        "value",
        DataDefinition::create("float")
            .label("Float value")
            .required(true),
    )]
}

fn list_string_properties(_: FieldTypeContext<'_>) -> Vec<(String, DataDefinition)> {
    vec![prop(
        "value",
        DataDefinition::create("string")
            .label("Text value")
            .constraint("Length", map(&[("max", i(255))]))
            .required(true),
    )]
}

fn list_string_columns(_: FieldTypeContext<'_>) -> PhpArray {
    arr(&[("value", map(&[("type", s("varchar")), ("length", i(255))]))])
}

fn value_index(_: FieldTypeContext<'_>) -> PhpArray {
    arr(&[("value", list(&[s("value")]))])
}

fn target_id_index(_: FieldTypeContext<'_>) -> PhpArray {
    arr(&[("target_id", list(&[s("target_id")]))])
}

fn format_index(_: FieldTypeContext<'_>) -> PhpArray {
    arr(&[("format", list(&[s("format")]))])
}

fn value_unique(_: FieldTypeContext<'_>) -> PhpArray {
    arr(&[("value", list(&[s("value")]))])
}

fn link_indexes(_: FieldTypeContext<'_>) -> PhpArray {
    arr(&[("uri", list(&[list(&[s("uri"), i(30)])]))])
}

fn file_foreign_keys(_: FieldTypeContext<'_>) -> PhpArray {
    arr(&[(
        "target_id",
        map(&[
            ("table", s("file_managed")),
            ("columns", map(&[("target_id", s("fid"))])),
        ]),
    )])
}

fn file_storage() -> PhpArray {
    arr(&[
        ("target_type", s("file")),
        ("display_field", b(false)),
        ("display_default", b(false)),
        ("uri_scheme", s("public")),
    ])
}

fn file_field() -> PhpArray {
    arr(&[
        ("file_extensions", s("txt")),
        ("file_directory", s("[date:custom:Y]-[date:custom:m]")),
        ("max_filesize", s("")),
        ("description_field", i(0)),
        ("handler", s("default")),
        ("handler_settings", empty()),
    ])
}

fn file_properties(ctx: FieldTypeContext<'_>) -> Vec<(String, DataDefinition)> {
    let mut out = entity_reference_properties(ctx);
    out.push(prop(
        "display",
        DataDefinition::create("boolean").label("Display"),
    ));
    out.push(prop(
        "description",
        DataDefinition::create("string").label("Description"),
    ));
    out
}

fn file_columns(_: FieldTypeContext<'_>) -> PhpArray {
    arr(&[
        (
            "target_id",
            map(&[
                ("description", s("The ID of the file entity.")),
                ("type", s("int")),
                ("unsigned", b(true)),
            ]),
        ),
        (
            "display",
            map(&[
                (
                    "description",
                    s(
                        "Flag to control whether this file should be displayed when viewing content.",
                    ),
                ),
                ("type", s("int")),
                ("size", s("tiny")),
                ("unsigned", b(true)),
                ("default", i(1)),
            ]),
        ),
        (
            "description",
            map(&[
                ("description", s("A description of the file.")),
                ("type", s("text")),
            ]),
        ),
    ])
}

fn file_column_groups() -> PhpArray {
    let group = |label: &str| map(&[("label", s(label)), ("translatable", b(true))]);
    arr(&[
        ("target_id", group("File")),
        ("display", group("Display")),
        ("description", group("Description")),
    ])
}

fn image_column_groups() -> PhpArray {
    let group = |label: &str| map(&[("label", s(label)), ("translatable", b(true))]);
    arr(&[
        (
            "file",
            map(&[
                ("label", s("File")),
                ("columns", list(&[s("target_id"), s("width"), s("height")])),
                ("require_all_groups_for_translation", b(true)),
            ]),
        ),
        ("alt", group("Alt")),
        ("title", group("Title")),
    ])
}

fn text_storage() -> PhpArray {
    arr(&[("max_length", i(255))])
}

fn text_columns(ctx: FieldTypeContext<'_>) -> PhpArray {
    arr(&[
        (
            "value",
            map(&[
                ("type", s("varchar")),
                (
                    "length",
                    ctx.setting("max_length").cloned().unwrap_or(Value::Null),
                ),
            ]),
        ),
        ("format", map(&[("type", s("varchar")), ("length", i(255))])),
    ])
}

fn text_constraints(ctx: FieldTypeContext<'_>) -> Vec<(String, Value)> {
    let Some(max) = ctx
        .setting("max_length")
        .filter(|v| rupal_typed_data::php::to_bool(v))
    else {
        return Vec::new();
    };
    let message = rupal_typed_data::php::translate(
        "%name: the text may not be longer than @max characters.",
        &[
            ("%name", ctx.label.unwrap_or_default().to_owned()),
            (
                "@max",
                rupal_typed_data::php::to_string(max).unwrap_or_default(),
            ),
        ],
        None,
    );
    vec![complex_value(
        "Length",
        map(&[("max", max.clone()), ("maxMessage", s(&message))]),
    )]
}

fn uri_properties(ctx: FieldTypeContext<'_>) -> Vec<(String, DataDefinition)> {
    vec![prop(
        "value",
        DataDefinition::create("uri")
            .label("URI value")
            .setting(
                "case_sensitive",
                ctx.setting("case_sensitive").cloned().unwrap_or(b(false)),
            )
            .required(true),
    )]
}

fn map_properties(_: FieldTypeContext<'_>) -> Vec<(String, DataDefinition)> {
    Vec::new()
}

fn map_columns(_: FieldTypeContext<'_>) -> PhpArray {
    arr(&[(
        "value",
        map(&[
            ("type", s("blob")),
            ("size", s("big")),
            ("serialize", b(true)),
        ]),
    )])
}

fn layout_section_properties(_: FieldTypeContext<'_>) -> Vec<(String, DataDefinition)> {
    vec![prop(
        "section",
        DataDefinition::create("layout_section").label("Layout Section"),
    )]
}

fn layout_section_columns(_: FieldTypeContext<'_>) -> PhpArray {
    arr(&[(
        "section",
        map(&[
            ("type", s("blob")),
            ("size", s("normal")),
            ("serialize", b(true)),
        ]),
    )])
}

fn no_schema_keys(_: FieldTypeContext<'_>) -> PhpArray {
    PhpArray::new()
}

/// The field types, sorted by ID: the attribute of each item class
/// (`#[FieldType(...)]`) and its static methods. The attribute values were
/// transcribed once from `getDefinitions()` of PHP Drupal 12.0.0-rc1
/// (`crates/rupal-field/tests/fixtures/field_types.json`).
pub static FIELD_TYPES: &[FieldTypeInfo] = &[
    FieldTypeInfo {
        id: "boolean",
        provider: "core",
        label: "Boolean",
        description: FieldTypeDescription::Text("True or false value"),
        category: "general",
        weight: 0,
        default_widget: Some("boolean_checkbox"),
        default_formatter: Some("boolean"),
        no_ui: false,
        list_class: "\\Drupal\\Core\\Field\\FieldItemList",
        cardinality: None,
        column_groups: none,
        storage_settings: none,
        field_settings: boolean_field,
        properties: boolean_properties,
        columns: tiny_int_columns,
        indexes: no_schema_keys,
        unique_keys: no_schema_keys,
        foreign_keys: no_schema_keys,
        main_property: Some("value"),
        constraints: none,
        options_provider: true,
        item_class_constraints: no_class_constraints,
    },
    FieldTypeInfo {
        id: "changed",
        provider: "core",
        label: "Last changed",
        description: FieldTypeDescription::Text(
            "An entity field containing a UNIX timestamp of when the entity has been last updated.",
        ),
        category: "general",
        weight: 0,
        default_widget: Some("datetime_timestamp"),
        default_formatter: Some("timestamp"),
        no_ui: true,
        list_class: "Drupal\\Core\\Field\\ChangedFieldItemList",
        cardinality: None,
        column_groups: none,
        storage_settings: none,
        field_settings: none,
        properties: timestamp_properties,
        columns: int_columns,
        indexes: no_schema_keys,
        unique_keys: no_schema_keys,
        foreign_keys: no_schema_keys,
        main_property: Some("value"),
        constraints: timestamp_type_constraints,
        options_provider: false,
        item_class_constraints: no_class_constraints,
    },
    FieldTypeInfo {
        id: "comment",
        provider: "comment",
        label: "Comments",
        description: FieldTypeDescription::Text(
            "Enable and configure how comments look and behave",
        ),
        category: "general",
        weight: 0,
        default_widget: Some("comment_default"),
        default_formatter: Some("comment_default"),
        no_ui: false,
        list_class: "Drupal\\comment\\CommentFieldItemList",
        cardinality: Some(1),
        column_groups: none,
        storage_settings: comment_storage,
        field_settings: comment_field,
        properties: comment_properties,
        columns: comment_columns,
        indexes: no_schema_keys,
        unique_keys: no_schema_keys,
        foreign_keys: no_schema_keys,
        main_property: Some("status"),
        constraints: none,
        options_provider: false,
        item_class_constraints: no_class_constraints,
    },
    FieldTypeInfo {
        id: "created",
        provider: "core",
        label: "Created",
        description: FieldTypeDescription::Text(
            "An entity field containing a UNIX timestamp of when the entity has been created.",
        ),
        category: "general",
        weight: 0,
        default_widget: Some("datetime_timestamp"),
        default_formatter: Some("timestamp"),
        no_ui: true,
        list_class: "\\Drupal\\Core\\Field\\FieldItemList",
        cardinality: None,
        column_groups: none,
        storage_settings: none,
        field_settings: none,
        properties: timestamp_properties,
        columns: int_columns,
        indexes: no_schema_keys,
        unique_keys: no_schema_keys,
        foreign_keys: no_schema_keys,
        main_property: Some("value"),
        constraints: timestamp_type_constraints,
        options_provider: false,
        item_class_constraints: no_class_constraints,
    },
    FieldTypeInfo {
        id: "daterange",
        provider: "datetime_range",
        label: "Datetime range",
        description: FieldTypeDescription::Lines(&[
            "A start and end, each using the Datetime format",
            "Choose either date and time, date only, or all day",
            "Example: 2001-01-15T07:28:08 to 2001-03-15T11:24:15",
        ]),
        category: "date_time",
        weight: 0,
        default_widget: Some("daterange_default"),
        default_formatter: Some("daterange_default"),
        no_ui: false,
        list_class: "Drupal\\datetime_range\\Plugin\\Field\\FieldType\\DateRangeFieldItemList",
        cardinality: None,
        column_groups: none,
        storage_settings: datetime_storage,
        field_settings: none,
        properties: daterange_properties,
        columns: daterange_columns,
        indexes: daterange_indexes,
        unique_keys: no_schema_keys,
        foreign_keys: no_schema_keys,
        main_property: Some("value"),
        constraints: none,
        options_provider: false,
        item_class_constraints: no_class_constraints,
    },
    FieldTypeInfo {
        id: "datetime",
        provider: "datetime",
        label: "Datetime",
        description: FieldTypeDescription::Lines(&[
            "Human-readable string format",
            "Choose either date or date and time",
            "Examples: 2001-01-15, 2001-01-15T05:28:07",
        ]),
        category: "date_time",
        weight: 0,
        default_widget: Some("datetime_default"),
        default_formatter: Some("datetime_default"),
        no_ui: false,
        list_class: "Drupal\\datetime\\Plugin\\Field\\FieldType\\DateTimeFieldItemList",
        cardinality: None,
        column_groups: none,
        storage_settings: datetime_storage,
        field_settings: none,
        properties: datetime_properties,
        columns: datetime_columns,
        indexes: value_index,
        unique_keys: no_schema_keys,
        foreign_keys: no_schema_keys,
        main_property: Some("value"),
        constraints: datetime_type_constraints,
        options_provider: false,
        item_class_constraints: no_class_constraints,
    },
    FieldTypeInfo {
        id: "decimal",
        provider: "core",
        label: "Decimal",
        description: FieldTypeDescription::Lines(&[
            "Number with a decimal part",
            "Limit of 32 digits (precision) with 10 decimal places (scale)",
            "Examples: 1.23, -1.23, 0.00, 3.1415926542653 (pi)",
        ]),
        category: "number",
        weight: -30,
        default_widget: Some("number"),
        default_formatter: Some("number_decimal"),
        no_ui: false,
        list_class: "\\Drupal\\Core\\Field\\FieldItemList",
        cardinality: None,
        column_groups: none,
        storage_settings: decimal_storage,
        field_settings: integer_field,
        properties: decimal_properties,
        columns: decimal_columns,
        indexes: no_schema_keys,
        unique_keys: no_schema_keys,
        foreign_keys: no_schema_keys,
        main_property: Some("value"),
        constraints: none,
        options_provider: false,
        item_class_constraints: numeric_constraints,
    },
    FieldTypeInfo {
        id: "email",
        provider: "core",
        label: "Email",
        description: FieldTypeDescription::Text(
            "An email address, optionally displayed as an email link",
        ),
        category: "general",
        weight: 0,
        default_widget: Some("email_default"),
        default_formatter: Some("basic_string"),
        no_ui: false,
        list_class: "\\Drupal\\Core\\Field\\FieldItemList",
        cardinality: None,
        column_groups: none,
        storage_settings: none,
        field_settings: none,
        properties: email_properties,
        columns: email_columns,
        indexes: no_schema_keys,
        unique_keys: no_schema_keys,
        foreign_keys: no_schema_keys,
        main_property: Some("value"),
        constraints: none,
        options_provider: false,
        item_class_constraints: email_constraints,
    },
    FieldTypeInfo {
        id: "entity_reference",
        provider: "core",
        label: "Entity reference",
        description: FieldTypeDescription::Lines(&[
            "Choose any content or configuration type to reference on the next screen",
        ]),
        category: "reference",
        weight: 0,
        default_widget: Some("entity_reference_autocomplete"),
        default_formatter: Some("entity_reference_label"),
        no_ui: false,
        list_class: "Drupal\\Core\\Field\\EntityReferenceFieldItemList",
        cardinality: None,
        column_groups: none,
        storage_settings: entity_reference_storage,
        field_settings: entity_reference_field,
        properties: entity_reference_properties,
        columns: entity_reference_columns,
        indexes: target_id_index,
        unique_keys: no_schema_keys,
        foreign_keys: no_schema_keys,
        main_property: Some("target_id"),
        constraints: none,
        options_provider: true,
        item_class_constraints: no_class_constraints,
    },
    FieldTypeInfo {
        id: "file",
        provider: "file",
        label: "File",
        description: FieldTypeDescription::Lines(&[
            "Downloadable files",
            "Configure allowed file extensions, maximum upload size, and storage location",
            "Examples: document (pdf, txt), audio (mp3), video (avi, mov), downloadable image (jpeg, png, webp, gif), etc.",
        ]),
        category: "file_upload",
        weight: 0,
        default_widget: Some("file_generic"),
        default_formatter: Some("file_default"),
        no_ui: false,
        list_class: "Drupal\\file\\Plugin\\Field\\FieldType\\FileFieldItemList",
        cardinality: None,
        column_groups: file_column_groups,
        storage_settings: file_storage,
        field_settings: file_field,
        properties: file_properties,
        columns: file_columns,
        indexes: target_id_index,
        unique_keys: no_schema_keys,
        foreign_keys: file_foreign_keys,
        main_property: Some("target_id"),
        constraints: image_type_constraints,
        options_provider: true,
        item_class_constraints: no_class_constraints,
    },
    FieldTypeInfo {
        id: "file_uri",
        provider: "file",
        label: "File URI",
        description: FieldTypeDescription::Text(
            "An entity field containing a file URI, and a computed root-relative file URL.",
        ),
        category: "general",
        weight: 0,
        default_widget: Some("uri"),
        default_formatter: Some("file_uri"),
        no_ui: true,
        list_class: "\\Drupal\\Core\\Field\\FieldItemList",
        cardinality: None,
        column_groups: none,
        storage_settings: file_uri_storage,
        field_settings: none,
        properties: file_uri_properties,
        columns: file_uri_columns,
        indexes: no_schema_keys,
        unique_keys: no_schema_keys,
        foreign_keys: no_schema_keys,
        main_property: Some("value"),
        constraints: none,
        options_provider: false,
        item_class_constraints: string_constraints,
    },
    FieldTypeInfo {
        id: "float",
        provider: "core",
        label: "Float",
        description: FieldTypeDescription::Lines(&[
            "Numbers with decimal parts and exponents",
            "Accuracy depends on limits from database and/or PHP",
            "Examples: 1.23, -1.23, 0.00e1, 1e100, 6.02214076e23",
        ]),
        category: "number",
        weight: -10,
        default_widget: Some("number"),
        default_formatter: Some("number_decimal"),
        no_ui: true,
        list_class: "\\Drupal\\Core\\Field\\FieldItemList",
        cardinality: None,
        column_groups: none,
        storage_settings: none,
        field_settings: integer_field,
        properties: float_properties,
        columns: float_columns,
        indexes: no_schema_keys,
        unique_keys: no_schema_keys,
        foreign_keys: no_schema_keys,
        main_property: Some("value"),
        constraints: none,
        options_provider: false,
        item_class_constraints: numeric_constraints,
    },
    FieldTypeInfo {
        id: "image",
        provider: "image",
        label: "Image",
        description: FieldTypeDescription::Lines(&[
            "Displayed images",
            "Additional configuration: max/min image dimensions; default image, alt text, and title",
            "Examples: displayed image (jpeg, png, webp, gif)",
        ]),
        category: "file_upload",
        weight: 0,
        default_widget: Some("image_image"),
        default_formatter: Some("image"),
        no_ui: false,
        list_class: "Drupal\\file\\Plugin\\Field\\FieldType\\FileFieldItemList",
        cardinality: None,
        column_groups: image_column_groups,
        storage_settings: image_storage,
        field_settings: image_field,
        properties: image_properties,
        columns: image_columns,
        indexes: target_id_index,
        unique_keys: no_schema_keys,
        foreign_keys: file_foreign_keys,
        main_property: Some("target_id"),
        constraints: image_type_constraints,
        options_provider: true,
        item_class_constraints: no_class_constraints,
    },
    FieldTypeInfo {
        id: "integer",
        provider: "core",
        label: "Integer",
        description: FieldTypeDescription::Lines(&[
            "Number without decimal part or fraction",
            "Values are positive, negative, or zero",
            "Maximum values depend on the system",
            "Examples: 123, -123, 0, 3 (pi)",
        ]),
        category: "number",
        weight: -50,
        default_widget: Some("number"),
        default_formatter: Some("number_integer"),
        no_ui: false,
        list_class: "\\Drupal\\Core\\Field\\FieldItemList",
        cardinality: None,
        column_groups: none,
        storage_settings: integer_storage,
        field_settings: integer_field,
        properties: integer_properties,
        columns: integer_columns,
        indexes: no_schema_keys,
        unique_keys: no_schema_keys,
        foreign_keys: no_schema_keys,
        main_property: Some("value"),
        constraints: none,
        options_provider: false,
        item_class_constraints: integer_constraints,
    },
    FieldTypeInfo {
        id: "language",
        provider: "core",
        label: "Language",
        description: FieldTypeDescription::Text("An entity field referencing a language."),
        category: "general",
        weight: 0,
        default_widget: Some("language_select"),
        default_formatter: Some("language"),
        no_ui: true,
        list_class: "\\Drupal\\Core\\Field\\FieldItemList",
        cardinality: None,
        column_groups: none,
        storage_settings: none,
        field_settings: none,
        properties: language_properties,
        columns: language_columns,
        indexes: no_schema_keys,
        unique_keys: no_schema_keys,
        foreign_keys: no_schema_keys,
        main_property: Some("value"),
        constraints: language_type_constraints,
        options_provider: true,
        item_class_constraints: no_class_constraints,
    },
    FieldTypeInfo {
        id: "layout_section",
        provider: "layout_builder",
        label: "Layout Section",
        description: FieldTypeDescription::Text("Layout Section"),
        category: "general",
        weight: 0,
        default_widget: None,
        default_formatter: None,
        no_ui: true,
        list_class: "Drupal\\layout_builder\\Field\\LayoutSectionItemList",
        cardinality: Some(-1),
        column_groups: none,
        storage_settings: none,
        field_settings: none,
        properties: layout_section_properties,
        columns: layout_section_columns,
        indexes: no_schema_keys,
        unique_keys: no_schema_keys,
        foreign_keys: no_schema_keys,
        main_property: Some("section"),
        constraints: none,
        options_provider: false,
        item_class_constraints: no_class_constraints,
    },
    FieldTypeInfo {
        id: "link",
        provider: "link",
        label: "Link",
        description: FieldTypeDescription::Text("A URL or internal path, with optional link text"),
        category: "general",
        weight: 0,
        default_widget: Some("link_default"),
        default_formatter: Some("link"),
        no_ui: false,
        list_class: "\\Drupal\\Core\\Field\\FieldItemList",
        cardinality: None,
        column_groups: none,
        storage_settings: none,
        field_settings: link_field,
        properties: link_properties,
        columns: link_columns,
        indexes: link_indexes,
        unique_keys: no_schema_keys,
        foreign_keys: no_schema_keys,
        main_property: Some("uri"),
        constraints: link_type_constraints,
        options_provider: false,
        item_class_constraints: no_class_constraints,
    },
    FieldTypeInfo {
        id: "list_float",
        provider: "options",
        label: "List (float)",
        description: FieldTypeDescription::Lines(&[
            "Values stored are floating-point numbers",
            "For example, 'Fraction': 0 => 0, .25 => 1/4, .75 => 3/4, 1 => 1",
        ]),
        category: "selection_list",
        weight: -10,
        default_widget: Some("options_select"),
        default_formatter: Some("list_default"),
        no_ui: true,
        list_class: "\\Drupal\\Core\\Field\\FieldItemList",
        cardinality: None,
        column_groups: none,
        storage_settings: list_storage,
        field_settings: none,
        properties: list_float_properties,
        columns: float_columns,
        indexes: value_index,
        unique_keys: no_schema_keys,
        foreign_keys: no_schema_keys,
        main_property: Some("value"),
        constraints: none,
        options_provider: true,
        item_class_constraints: no_class_constraints,
    },
    FieldTypeInfo {
        id: "list_integer",
        provider: "options",
        label: "Integer",
        description: FieldTypeDescription::Lines(&[
            "Values are whole numbers",
            "Example: Disagree (-1), Neutral (0), Agree (1)",
        ]),
        category: "selection_list",
        weight: -30,
        default_widget: Some("options_select"),
        default_formatter: Some("list_default"),
        no_ui: false,
        list_class: "\\Drupal\\Core\\Field\\FieldItemList",
        cardinality: None,
        column_groups: none,
        storage_settings: list_storage,
        field_settings: none,
        properties: list_integer_properties,
        columns: int_columns,
        indexes: value_index,
        unique_keys: no_schema_keys,
        foreign_keys: no_schema_keys,
        main_property: Some("value"),
        constraints: none,
        options_provider: true,
        item_class_constraints: no_class_constraints,
    },
    FieldTypeInfo {
        id: "list_string",
        provider: "options",
        label: "Text",
        description: FieldTypeDescription::Lines(&[
            "Values are text strings",
            "Example: Apple ('apple'), Mango ('mango'), Black Cherry ('black_cherry')",
            "Example: Portrait ('1:2'), Square ('1:1'), Landscape ('4:3')",
            "Example: Most ('0.9'), Half ('0.5'), Some ('0.3')",
        ]),
        category: "selection_list",
        weight: -50,
        default_widget: Some("options_select"),
        default_formatter: Some("list_default"),
        no_ui: false,
        list_class: "\\Drupal\\Core\\Field\\FieldItemList",
        cardinality: None,
        column_groups: none,
        storage_settings: list_storage,
        field_settings: none,
        properties: list_string_properties,
        columns: list_string_columns,
        indexes: value_index,
        unique_keys: no_schema_keys,
        foreign_keys: no_schema_keys,
        main_property: Some("value"),
        constraints: none,
        options_provider: true,
        item_class_constraints: no_class_constraints,
    },
    FieldTypeInfo {
        id: "map",
        provider: "core",
        label: "Map",
        description: FieldTypeDescription::Text(
            "An entity field for storing a serialized array of values.",
        ),
        category: "general",
        weight: 0,
        default_widget: None,
        default_formatter: None,
        no_ui: true,
        list_class: "Drupal\\Core\\Field\\MapFieldItemList",
        cardinality: None,
        column_groups: none,
        storage_settings: none,
        field_settings: none,
        properties: map_properties,
        columns: map_columns,
        indexes: no_schema_keys,
        unique_keys: no_schema_keys,
        foreign_keys: no_schema_keys,
        main_property: None,
        constraints: none,
        options_provider: false,
        item_class_constraints: no_class_constraints,
    },
    FieldTypeInfo {
        id: "password",
        provider: "core",
        label: "Password",
        description: FieldTypeDescription::Text("An entity field containing a password value."),
        category: "general",
        weight: 0,
        default_widget: None,
        default_formatter: None,
        no_ui: true,
        list_class: "\\Drupal\\Core\\Field\\FieldItemList",
        cardinality: None,
        column_groups: none,
        storage_settings: string_storage,
        field_settings: none,
        properties: password_properties,
        columns: string_columns,
        indexes: no_schema_keys,
        unique_keys: no_schema_keys,
        foreign_keys: no_schema_keys,
        main_property: Some("value"),
        constraints: none,
        options_provider: false,
        item_class_constraints: string_constraints,
    },
    FieldTypeInfo {
        id: "path",
        provider: "path",
        label: "Path",
        description: FieldTypeDescription::Text(
            "An entity field containing a path alias and related data.",
        ),
        category: "general",
        weight: 0,
        default_widget: Some("path"),
        default_formatter: None,
        no_ui: true,
        list_class: "Drupal\\path\\Plugin\\Field\\FieldType\\PathFieldItemList",
        cardinality: None,
        column_groups: none,
        storage_settings: none,
        field_settings: none,
        properties: path_properties,
        columns: no_columns,
        indexes: no_schema_keys,
        unique_keys: no_schema_keys,
        foreign_keys: no_schema_keys,
        main_property: Some("alias"),
        constraints: path_type_constraints,
        options_provider: false,
        item_class_constraints: no_class_constraints,
    },
    FieldTypeInfo {
        id: "string",
        provider: "core",
        label: "Short text",
        description: FieldTypeDescription::Lines(&[
            "Uses a one-line text field for input",
            "Efficient storage",
            "Fixed maximum length (up to 16383 characters)",
            "May be faster for searching and sorting",
            "Recommended for titles and names",
        ]),
        category: "plain_text",
        weight: -10,
        default_widget: Some("string_textfield"),
        default_formatter: Some("string"),
        no_ui: false,
        list_class: "\\Drupal\\Core\\Field\\FieldItemList",
        cardinality: None,
        column_groups: none,
        storage_settings: string_storage,
        field_settings: none,
        properties: string_properties,
        columns: string_columns,
        indexes: no_schema_keys,
        unique_keys: no_schema_keys,
        foreign_keys: no_schema_keys,
        main_property: Some("value"),
        constraints: none,
        options_provider: false,
        item_class_constraints: string_constraints,
    },
    FieldTypeInfo {
        id: "string_long",
        provider: "core",
        label: "Long text",
        description: FieldTypeDescription::Lines(&[
            "Uses a text area (multiple rows) for input",
            "No fixed maximum length",
            "May use more storage and be slower searching and sorting",
            "Use for longer text without formatting",
        ]),
        category: "plain_text",
        weight: -5,
        default_widget: Some("string_textarea"),
        default_formatter: Some("basic_string"),
        no_ui: false,
        list_class: "\\Drupal\\Core\\Field\\FieldItemList",
        cardinality: None,
        column_groups: none,
        storage_settings: string_long_storage,
        field_settings: none,
        properties: string_properties,
        columns: string_long_columns,
        indexes: no_schema_keys,
        unique_keys: no_schema_keys,
        foreign_keys: no_schema_keys,
        main_property: Some("value"),
        constraints: none,
        options_provider: false,
        item_class_constraints: no_class_constraints,
    },
    FieldTypeInfo {
        id: "text",
        provider: "text",
        label: "Short text",
        description: FieldTypeDescription::Lines(&[
            "Uses a one-line text field for input",
            "Efficient storage",
            "Fixed maximum length (up to 16383 characters)",
            "May be faster for searching and sorting",
            "Recommended for titles and names that need markup for bold, italic or links",
        ]),
        category: "formatted_text",
        weight: 0,
        default_widget: Some("text_textfield"),
        default_formatter: Some("text_default"),
        no_ui: false,
        list_class: "Drupal\\text\\Plugin\\Field\\FieldType\\TextFieldItemList",
        cardinality: None,
        column_groups: none,
        storage_settings: text_storage,
        field_settings: text_long_field,
        properties: text_properties,
        columns: text_columns,
        indexes: format_index,
        unique_keys: no_schema_keys,
        foreign_keys: no_schema_keys,
        main_property: Some("value"),
        constraints: none,
        options_provider: false,
        item_class_constraints: text_constraints,
    },
    FieldTypeInfo {
        id: "text_long",
        provider: "text",
        label: "Long text",
        description: FieldTypeDescription::Lines(&[
            "Uses a text area (multiple rows) for input",
            "No fixed maximum length",
            "Recommended for styled longer texts, like body without summary",
        ]),
        category: "formatted_text",
        weight: 0,
        default_widget: Some("text_textarea"),
        default_formatter: Some("text_default"),
        no_ui: false,
        list_class: "Drupal\\text\\Plugin\\Field\\FieldType\\TextFieldItemList",
        cardinality: None,
        column_groups: none,
        storage_settings: none,
        field_settings: text_long_field,
        properties: text_properties,
        columns: text_long_columns,
        indexes: format_index,
        unique_keys: no_schema_keys,
        foreign_keys: no_schema_keys,
        main_property: Some("value"),
        constraints: none,
        options_provider: false,
        item_class_constraints: no_class_constraints,
    },
    FieldTypeInfo {
        id: "timestamp",
        provider: "core",
        label: "Timestamp",
        description: FieldTypeDescription::Lines(&[
            "Date and time stored in seconds since January 1, 1970 (UTC)",
            "Allowed values: 1901-12-13 to 2038-01-19 03:14:07 UTC",
            "Compact and efficient for storage, sorting and calculations",
            "Example: 979536485",
        ]),
        category: "date_time",
        weight: 0,
        default_widget: Some("datetime_timestamp"),
        default_formatter: Some("timestamp"),
        no_ui: false,
        list_class: "\\Drupal\\Core\\Field\\FieldItemList",
        cardinality: None,
        column_groups: none,
        storage_settings: none,
        field_settings: none,
        properties: timestamp_properties,
        columns: int_columns,
        indexes: no_schema_keys,
        unique_keys: no_schema_keys,
        foreign_keys: no_schema_keys,
        main_property: Some("value"),
        constraints: timestamp_type_constraints,
        options_provider: false,
        item_class_constraints: no_class_constraints,
    },
    FieldTypeInfo {
        id: "uri",
        provider: "core",
        label: "URI",
        description: FieldTypeDescription::Text("An entity field containing a URI."),
        category: "general",
        weight: 0,
        default_widget: Some("uri"),
        default_formatter: Some("uri_link"),
        no_ui: true,
        list_class: "\\Drupal\\Core\\Field\\FieldItemList",
        cardinality: None,
        column_groups: none,
        storage_settings: file_uri_storage,
        field_settings: none,
        properties: uri_properties,
        columns: file_uri_columns,
        indexes: no_schema_keys,
        unique_keys: no_schema_keys,
        foreign_keys: no_schema_keys,
        main_property: Some("value"),
        constraints: none,
        options_provider: false,
        item_class_constraints: string_constraints,
    },
    FieldTypeInfo {
        id: "uuid",
        provider: "core",
        label: "UUID",
        description: FieldTypeDescription::Text("An entity field containing a UUID."),
        category: "general",
        weight: 0,
        default_widget: None,
        default_formatter: Some("string"),
        no_ui: true,
        list_class: "\\Drupal\\Core\\Field\\FieldItemList",
        cardinality: None,
        column_groups: none,
        storage_settings: uuid_storage,
        field_settings: none,
        properties: string_properties,
        columns: string_columns,
        indexes: no_schema_keys,
        unique_keys: value_unique,
        foreign_keys: no_schema_keys,
        main_property: Some("value"),
        constraints: uuid_type_constraints,
        options_provider: false,
        item_class_constraints: string_constraints,
    },
];

/// The field type with this ID (same as [`field_type`]).
#[must_use]
pub fn field_type_info(id: &str) -> Option<&'static FieldTypeInfo> {
    field_type(id)
}

/// The field type with this ID.
#[must_use]
pub fn field_type(id: &str) -> Option<&'static FieldTypeInfo> {
    FIELD_TYPES.iter().find(|t| t.id == id)
}

macro_rules! item_data_type {
    ($($id:literal => $constraints:expr, $options:expr;)*) => {
        $(inventory::submit! {
            DataTypeInfo {
                id: concat!("field_item:", $id),
                provider: "core",
                kind: DataTypeKind::Complex,
                constraints: $constraints,
                options_provider: $options,
                unwrap: false,
            }
        })*
    };
}

item_data_type! {
    "boolean" => none, true;
    "changed" => timestamp_type_constraints, false;
    "comment" => none, false;
    "created" => timestamp_type_constraints, false;
    "daterange" => none, false;
    "datetime" => datetime_type_constraints, false;
    "decimal" => none, false;
    "email" => none, false;
    "entity_reference" => none, true;
    "file" => image_type_constraints, true;
    "file_uri" => none, false;
    "float" => none, false;
    "image" => image_type_constraints, true;
    "integer" => none, false;
    "language" => language_type_constraints, true;
    "layout_section" => none, false;
    "link" => link_type_constraints, false;
    "list_float" => none, true;
    "list_integer" => none, true;
    "list_string" => none, true;
    "map" => none, false;
    "password" => none, false;
    "path" => path_type_constraints, false;
    "string" => none, false;
    "string_long" => none, false;
    "text" => none, false;
    "text_long" => none, false;
    "timestamp" => timestamp_type_constraints, false;
    "uri" => none, false;
    "uuid" => uuid_type_constraints, false;
}

inventory::submit! {
    DataTypeInfo {
        id: "entity_reference",
        provider: "core",
        kind: DataTypeKind::Reference,
        constraints: none,
        options_provider: false,
        unwrap: true,
    }
}
