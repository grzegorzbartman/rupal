//! `ViewsData`: the tables and fields that views can use, from typed
//! `hook_views_data()` registrations (`EntityViewsData` of node and user and
//! `views_field_default_views_data()` of their base fields).
//!
//! Only what the executable reads is typed: base tables (base field, entity
//! type, access query tag), joins to other tables, relationships and the
//! handler IDs per field. The handler options themselves come from the view
//! config (`plugin_id` and the options).

use std::collections::BTreeMap;

/// `$data[$table]['table']['base']`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BaseTable {
    /// `field`: the base field (`nid`).
    pub field: String,
    /// `access query tag` (`node_access`).
    pub access_query_tag: Option<String>,
}

/// `$data[$table]['table']['join'][$left_table]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JoinDef {
    /// `left_field`.
    pub left_field: String,
    /// `field`.
    pub field: String,
    /// `extra`: more conditions of the join.
    pub extra: Vec<JoinExtra>,
    /// `type` (`LEFT` unless the views data says `INNER`).
    pub kind: crate::query::JoinType,
}

/// One `extra` condition of a join (`JoinPluginBase::buildExtra()`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JoinExtra {
    /// `field` of the joined table.
    pub field: String,
    /// `value` (a placeholder) or `left_field` (a column of the left table).
    pub value: JoinExtraValue,
    /// `table`: the field is a column of this table (the left table's
    /// alias when it is the left table) instead of the joined table.
    pub table: Option<String>,
}

/// The right side of a [`JoinExtra`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JoinExtraValue {
    /// `'value' => 0` (`'numeric' => TRUE`).
    Int(i64),
    /// `'value' => 'node'`.
    Str(String),
    /// `'left_field' => 'langcode'`.
    LeftField(String),
}

/// `$data[$table][$field]['relationship']`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RelationshipDef {
    /// `id` (`standard`).
    pub id: String,
    /// `base`: the table it joins (`users_field_data`).
    pub base: String,
    /// `base field` (`uid`).
    pub base_field: String,
    /// `relationship field`: the left column when it is not the handler's
    /// field (`RelationshipPluginBase::init()`: the `node` relationship of
    /// comments joins on `entity_id`).
    pub relationship_field: Option<String>,
    /// `extra` conditions of the join.
    pub extra: Vec<JoinExtra>,
    /// `entity_reverse`: `field table` (`node__field_tags`), the table
    /// between the two entity tables.
    pub field_table: Option<String>,
    /// `entity_reverse`: `field field` (`field_tags_target_id`).
    pub field_field: String,
    /// `entity_reverse`: `field_name` (the alias prefix).
    pub field_name: String,
}

/// The handlers of one field (`$data[$table][$field]`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FieldData {
    /// `real field` (the column; the field name when missing).
    pub real_field: Option<String>,
    /// `entity field`.
    pub entity_field: Option<String>,
    /// `field.id`.
    pub field: Option<String>,
    /// `filter.id`.
    pub filter: Option<String>,
    /// `filter.use_equal` (boolean filters of entity fields).
    pub filter_use_equal: bool,
    /// `sort.id`.
    pub sort: Option<String>,
    /// `argument.id`.
    pub argument: Option<String>,
    /// `relationship`.
    pub relationship: Option<RelationshipDef>,
    /// `field.format` of a `markup` field: a format ID.
    pub markup_format: Option<String>,
    /// `field.format.field` of a `markup` field: the column that holds
    /// the format ID (an additional field).
    pub markup_format_field: Option<String>,
}

/// One table of `ViewsData`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TableData {
    /// `table.base`.
    pub base: Option<BaseTable>,
    /// `table.entity type`.
    pub entity_type: Option<String>,
    /// `table.entity revision`: a revision table (its rows are revisions,
    /// the entity table info uses the revision key).
    pub entity_revision: bool,
    /// `table.join`: left table => join.
    pub join: Vec<(String, JoinDef)>,
    /// The fields in registration order.
    pub fields: Vec<(String, FieldData)>,
}

impl TableData {
    /// `$data[$table][$field]`.
    pub fn field(&self, name: &str) -> Option<&FieldData> {
        self.fields.iter().find(|(k, _)| k == name).map(|(_, f)| f)
    }

    /// `$data[$table][$field]` to change (added when missing).
    pub fn field_mut(&mut self, name: &str) -> &mut FieldData {
        if let Some(i) = self.fields.iter().position(|(k, _)| k == name) {
            return &mut self.fields[i].1;
        }
        self.fields.push((name.to_owned(), FieldData::default()));
        let last = self.fields.len() - 1;
        &mut self.fields[last].1
    }
}

/// `views.views_data`.
#[derive(Debug, Clone, Default)]
pub struct ViewsData {
    tables: BTreeMap<String, TableData>,
}

/// A `hook_views_data()` implementation of a module.
#[derive(Debug)]
pub struct ViewsDataRegistration {
    /// The module.
    pub module: &'static str,
    /// Adds the module's tables.
    pub build: fn(&mut ViewsData),
}

inventory::collect!(ViewsDataRegistration);

impl ViewsData {
    /// The data of all registered modules (`ViewsData::getAll()`).
    #[must_use]
    pub fn collect() -> Self {
        let mut data = Self::default();
        for r in inventory::iter::<ViewsDataRegistration> {
            (r.build)(&mut data);
        }
        data
    }

    /// `get($table)`.
    pub fn table(&self, name: &str) -> Option<&TableData> {
        self.tables.get(name)
    }

    /// The table, created when missing.
    pub fn table_mut(&mut self, name: &str) -> &mut TableData {
        self.tables.entry(name.to_owned()).or_default()
    }

    /// `$data[$table][$field]`.
    pub fn field(&self, table: &str, field: &str) -> Option<&FieldData> {
        self.table(table).and_then(|t| t.field(field))
    }
}

/// The handler IDs `EntityViewsData::mapSingleFieldViewsData()` gives a base
/// field of a field type: `(field, filter, sort, argument)`.
fn handlers_for(field_type: &str) -> (&'static str, &'static str, &'static str, &'static str) {
    match field_type {
        "boolean" => ("field", "boolean", "standard", "numeric"),
        "created" | "changed" | "timestamp" => ("field", "date", "date", "date"),
        "integer" | "entity_reference" => ("field", "numeric", "standard", "numeric"),
        "language" => ("field", "language", "standard", "language"),
        _ => ("field", "string", "standard", "string"),
    }
}

fn base_field<'a>(table: &'a mut TableData, name: &str, field_type: &str) -> &'a mut FieldData {
    let (field, filter, sort, argument) = handlers_for(field_type);
    let f = table.field_mut(name);
    f.entity_field = Some(name.to_owned());
    f.field = Some(field.into());
    f.filter = Some(filter.into());
    f.filter_use_equal = field_type == "boolean";
    f.sort = Some(sort.into());
    f.argument = Some(argument.into());
    f
}

/// `NodeViewsData::getViewsData()` (the parts the default views use).
pub fn node_views_data(data: &mut ViewsData) {
    let node = data.table_mut("node");
    node.entity_type = Some("node".into());
    node.base = Some(BaseTable {
        field: "nid".into(),
        access_query_tag: Some("node_access".into()),
    });
    for (name, id) in [
        ("node_bulk_form", "node_bulk_form"),
        ("operations", "entity_operations"),
    ] {
        node.field_mut(name).field = Some(id.into());
    }

    let t = data.table_mut("node_field_data");
    t.entity_type = Some("node".into());
    t.base = Some(BaseTable {
        field: "nid".into(),
        access_query_tag: Some("node_access".into()),
    });
    t.join.push((
        "node".into(),
        JoinDef {
            left_field: "nid".into(),
            field: "nid".into(),
            extra: Vec::new(),
            kind: crate::query::JoinType::Left,
        },
    ));
    for (name, field_type) in [
        ("nid", "integer"),
        ("type", "entity_reference"),
        ("langcode", "language"),
        ("status", "boolean"),
        ("title", "string"),
        ("created", "created"),
        ("changed", "changed"),
        ("promote", "boolean"),
        ("sticky", "boolean"),
    ] {
        base_field(t, name, field_type);
    }
    if let Some(f) = t.fields.iter_mut().find(|(k, _)| k == "type") {
        f.1.filter = Some("bundle".into());
    }
    let uid = base_field(t, "uid", "entity_reference");
    uid.relationship = Some(RelationshipDef {
        id: "standard".into(),
        base: "users_field_data".into(),
        base_field: "uid".into(),
        ..RelationshipDef::default()
    });
    let extra = t.field_mut("status_extra");
    extra.filter = Some("node_status".into());
    // NodeViewsData: the date arguments of `created` and `changed`.
    for column in ["created", "changed"] {
        for (suffix, argument) in [
            ("fulldate", "date_fulldate"),
            ("year_month", "date_year_month"),
            ("year", "date_year"),
            ("month", "date_month"),
            ("day", "date_day"),
            ("week", "date_week"),
        ] {
            let f = t.field_mut(&format!("{column}_{suffix}"));
            f.real_field = Some(column.into());
            f.argument = Some(argument.into());
        }
    }
    // TaxonomyViewsHooks::viewsDataAlter(): the terms of the node
    // (`node_term_data` through `taxonomy_index`).
    let term = t.field_mut("term_node_tid");
    term.real_field = Some("nid".into());
    term.relationship = Some(RelationshipDef {
        id: "node_term_data".into(),
        base: "taxonomy_term_field_data".into(),
        base_field: "tid".into(),
        ..RelationshipDef::default()
    });

    // EntityViewsData: the revision data table as a base table of
    // revisions (`vid`, no access query tag), the relationship to the data
    // table of the same language, the author; NodeViewsData; the
    // content_moderation `moderation_state` field and filter of node
    // tables (ViewsData of content_moderation); the
    // `latest_translation_affected_revision` filter of the revision table
    // (`moderated_content`).
    let r = data.table_mut("node_field_revision");
    r.entity_type = Some("node".into());
    r.entity_revision = true;
    r.base = Some(BaseTable {
        field: "vid".into(),
        access_query_tag: None,
    });
    for (name, field_type) in [
        ("vid", "integer"),
        ("langcode", "language"),
        ("status", "boolean"),
        ("title", "string"),
        ("created", "created"),
        ("changed", "changed"),
        ("promote", "boolean"),
        ("sticky", "boolean"),
        ("revision_translation_affected", "boolean"),
        ("default_langcode", "boolean"),
    ] {
        base_field(r, name, field_type);
    }
    let nid = base_field(r, "nid", "integer");
    nid.argument = Some("node_nid".into());
    nid.relationship = Some(RelationshipDef {
        id: "standard".into(),
        base: "node_field_data".into(),
        base_field: "nid".into(),
        relationship_field: None,
        extra: vec![JoinExtra {
            field: "langcode".into(),
            value: JoinExtraValue::LeftField("langcode".into()),
            table: None,
        }],
        ..RelationshipDef::default()
    });
    base_field(r, "uid", "entity_reference").relationship = Some(RelationshipDef {
        id: "standard".into(),
        base: "users_field_data".into(),
        base_field: "uid".into(),
        ..RelationshipDef::default()
    });
    for table in ["node_field_data", "node_field_revision"] {
        let m = data.table_mut(table).field_mut("moderation_state");
        m.field = Some("moderation_state_field".into());
        m.filter = Some("moderation_state_filter".into());
        m.sort = Some("moderation_state_sort".into());
    }
    let rev = data.table_mut("node_revision");
    rev.entity_type = Some("node".into());
    rev.entity_revision = true;
    rev.field_mut("operations").field = Some("entity_operations".into());
    rev.field_mut("latest_translation_affected_revision").filter =
        Some("latest_translation_affected_revision".into());
}

/// `UserViewsData::getViewsData()` (the parts the default views use).
pub fn user_views_data(data: &mut ViewsData) {
    let t = data.table_mut("users_field_data");
    t.entity_type = Some("user".into());
    t.base = Some(BaseTable {
        field: "uid".into(),
        access_query_tag: Some("user_access".into()),
    });
    for (name, field_type) in [
        ("uid", "integer"),
        ("name", "string"),
        ("mail", "email"),
        ("langcode", "language"),
        ("status", "boolean"),
        ("created", "created"),
        ("changed", "changed"),
        ("access", "timestamp"),
        ("login", "timestamp"),
        ("default_langcode", "boolean"),
    ] {
        base_field(t, name, field_type);
    }
    // UserViewsData: `uid_raw` (the uid as a number), the bulk form, the
    // operations, the roles field and filters and the permission filter.
    let raw = t.field_mut("uid_raw");
    raw.real_field = Some("uid".into());
    raw.filter = Some("numeric".into());
    let users = data.table_mut("users");
    users.entity_type = Some("user".into());
    // EntityViewsData: the base table joined to the data table (INNER);
    // UserViewsData: `uid_current`.
    users.join.push((
        "users_field_data".into(),
        JoinDef {
            left_field: "uid".into(),
            field: "uid".into(),
            extra: Vec::new(),
            kind: crate::query::JoinType::Inner,
        },
    ));
    let current = users.field_mut("uid_current");
    current.real_field = Some("uid".into());
    current.filter = Some("user_current".into());
    for (name, id) in [
        ("user_bulk_form", "user_bulk_form"),
        ("operations", "entity_operations"),
    ] {
        users.field_mut(name).field = Some(id.into());
    }
    let roles = data.table_mut("user__roles");
    roles.join = vec![(
        "users_field_data".into(),
        JoinDef {
            left_field: "uid".into(),
            field: "entity_id".into(),
            // A field table: `deleted = 0`.
            extra: vec![JoinExtra {
                field: "deleted".into(),
                value: JoinExtraValue::Int(0),
                table: None,
            }],
            kind: crate::query::JoinType::Left,
        },
    )];
    let r = roles.field_mut("roles_target_id");
    r.real_field = Some("roles_target_id".into());
    r.field = Some("user_roles".into());
    r.filter = Some("user_roles".into());
    let p = roles.field_mut("permission");
    p.real_field = Some("roles_target_id".into());
    p.filter = Some("user_permissions".into());
    let views = data.table_mut("views");
    views.field_mut("combine").filter = Some("combine".into());
}

/// `DblogViewsHooks::viewsData()`: the `watchdog` base table. A stand-in of the dblog module, like the node and user data.
pub fn dblog_views_data(data: &mut ViewsData) {
    let t = data.table_mut("watchdog");
    t.base = Some(BaseTable {
        field: "wid".into(),
        access_query_tag: None,
    });
    for (name, field, filter, sort, argument) in [
        ("wid", "standard", "numeric", "standard", "numeric"),
        ("uid", "standard", "numeric", "", "numeric"),
        ("type", "standard", "dblog_types", "standard", "string"),
        ("message", "dblog_message", "string", "standard", "string"),
        ("variables", "serialized", "string", "standard", "string"),
        ("severity", "machine_name", "in_operator", "standard", ""),
        ("link", "dblog_operations", "string", "standard", "string"),
        ("location", "standard", "string", "standard", "string"),
        ("referer", "standard", "string", "standard", "string"),
        ("hostname", "standard", "string", "standard", "string"),
        ("timestamp", "date", "date", "date", "date"),
    ] {
        let f = t.field_mut(name);
        let opt = |v: &str| (!v.is_empty()).then(|| v.to_owned());
        f.field = opt(field);
        f.filter = opt(filter);
        f.sort = opt(sort);
        f.argument = opt(argument);
    }
    t.field_mut("uid").relationship = Some(RelationshipDef {
        id: "standard".into(),
        base: "users_field_data".into(),
        base_field: "uid".into(),
        ..RelationshipDef::default()
    });
}

/// `TermViewsData::getViewsData()`: `taxonomy_index` and the term data
/// table (the parts the default views use).
pub fn taxonomy_views_data(data: &mut ViewsData) {
    let t = data.table_mut("taxonomy_term_field_data");
    t.entity_type = Some("taxonomy_term".into());
    t.base = Some(BaseTable {
        field: "tid".into(),
        access_query_tag: Some("taxonomy_term_access".into()),
    });
    for (name, field_type) in [
        ("tid", "integer"),
        ("vid", "entity_reference"),
        ("name", "string"),
        ("status", "boolean"),
        ("langcode", "language"),
        ("changed", "changed"),
    ] {
        base_field(t, name, field_type);
    }
    // TermViewsData: `taxonomy_term_field_data` joins `taxonomy_index` on the
    // term ID (the name of a `taxonomy_index_tid` summary).
    t.join.push((
        "taxonomy_index".into(),
        JoinDef {
            left_field: "tid".into(),
            field: "tid".into(),
            extra: Vec::new(),
            kind: crate::query::JoinType::Left,
        },
    ));
    let i = data.table_mut("taxonomy_index");
    for (left, left_field, field) in [
        ("taxonomy_term_field_data", "tid", "tid"),
        ("node_field_data", "nid", "nid"),
        ("taxonomy_term__parent", "entity_id", "tid"),
    ] {
        i.join.push((
            left.into(),
            JoinDef {
                left_field: left_field.into(),
                field: field.into(),
                extra: Vec::new(),
                kind: crate::query::JoinType::Left,
            },
        ));
    }
    let tid = i.field_mut("tid");
    tid.argument = Some("taxonomy_index_tid".into());
    tid.filter = Some("taxonomy_index_tid".into());
    i.field_mut("status").filter = Some("boolean".into());
    let sticky = i.field_mut("sticky");
    sticky.filter = Some("boolean".into());
    sticky.sort = Some("standard".into());
    let created = i.field_mut("created");
    created.sort = Some("date".into());
    created.filter = Some("date".into());
}

/// A configurable field storage (`field.storage.<entity type>.<field>`):
/// what `views_field_default_views_data()` needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldStorage {
    /// The entity type (`node`).
    pub entity_type: String,
    /// The field name (`field_tags`).
    pub field_name: String,
    /// The field type (`entity_reference`).
    pub field_type: String,
    /// `settings.target_type` of reference fields.
    pub target_type: Option<String>,
    /// The join on the language (`FieldViewsDataProvider`: translation join
    /// type `language`): some field config of the storage is translatable.
    /// `false` when none is (type `none`: untranslatable fields keep their
    /// rows in the default language only). The `language_bundle` type
    /// (translatable on some bundles only) joins on the language too (its
    /// `field_or_language_join` is not ported).
    pub language_join: bool,
}

/// The columns of a field type (`FieldItemInterface::schema()`).
fn field_columns(field_type: &str) -> &'static [&'static str] {
    match field_type {
        "text" | "text_long" => &["value", "format"],
        "text_with_summary" => &["value", "summary", "format"],
        "entity_reference" => &["target_id"],
        "image" => &["target_id", "alt", "title", "width", "height"],
        "file" => &["target_id", "display", "description"],
        "link" => &["uri", "title", "options"],
        _ => &["value"],
    }
}

impl ViewsData {
    /// `views_field_default_views_data()` of configurable fields: the
    /// dedicated table `<entity type>__<field>` joined to the entity's data
    /// table on the ID, `deleted = 0` and the language, with one views
    /// field per column (`<field>_<column>`). Only node fields join a data
    /// table for now.
    pub fn add_field_storages(&mut self, storages: &[FieldStorage]) {
        for f in storages {
            let (data_table, id) = match f.entity_type.as_str() {
                "node" => ("node_field_data", "nid"),
                "user" => ("users_field_data", "uid"),
                "taxonomy_term" => ("taxonomy_term_field_data", "tid"),
                _ => continue,
            };
            let table = format!("{}__{}", f.entity_type, f.field_name);
            let t = self.table_mut(&table);
            t.join = vec![(
                data_table.into(),
                JoinDef {
                    left_field: id.into(),
                    field: "entity_id".into(),
                    extra: std::iter::once(JoinExtra {
                        field: "deleted".into(),
                        value: JoinExtraValue::Int(0),
                        table: None,
                    })
                    .chain(f.language_join.then(|| JoinExtra {
                        field: "langcode".into(),
                        value: JoinExtraValue::LeftField("langcode".into()),
                        table: None,
                    }))
                    .collect(),
                    kind: crate::query::JoinType::Left,
                },
            )];
            for column in field_columns(&f.field_type) {
                let name = format!("{}_{column}", f.field_name);
                let reference = f.field_type == "entity_reference" && *column == "target_id";
                let numeric = reference || matches!(*column, "width" | "height" | "display");
                let c = t.field_mut(&name);
                c.real_field = Some(name.clone());
                c.field = Some("field".into());
                c.sort = Some("standard".into());
                c.filter = Some(
                    if reference && f.target_type.as_deref() == Some("taxonomy_term") {
                        "taxonomy_index_tid"
                    } else if numeric {
                        "numeric"
                    } else {
                        "string"
                    }
                    .into(),
                );
                c.argument = Some(if numeric { "numeric" } else { "string" }.into());
            }
            // core_field_views_data(): the reverse relationship on the
            // target's data table (`reverse__<entity type>__<field>`).
            let target = match f.target_type.as_deref() {
                Some("node") => Some("node_field_data"),
                Some("user") => Some("users_field_data"),
                Some("taxonomy_term") => Some("taxonomy_term_field_data"),
                _ => None,
            };
            if f.field_type == "entity_reference"
                && let Some(target) = target
            {
                let name = format!("reverse__{}__{}", f.entity_type, f.field_name);
                self.table_mut(target).field_mut(&name).relationship = Some(RelationshipDef {
                    id: "entity_reverse".into(),
                    base: data_table.into(),
                    base_field: id.into(),
                    relationship_field: None,
                    extra: vec![JoinExtra {
                        field: "deleted".into(),
                        value: JoinExtraValue::Int(0),
                        table: None,
                    }],
                    field_table: Some(table.clone()),
                    field_field: format!("{}_target_id", f.field_name),
                    field_name: f.field_name.clone(),
                });
            }
        }
    }
}

/// `BlockContentViewsData::getViewsData()` (the parts the `block_content`
/// view uses): the data table as base table (`block_content_access`), the
/// `block_content` table with the operations field.
pub fn block_content_views_data(data: &mut ViewsData) {
    let t = data.table_mut("block_content_field_data");
    t.entity_type = Some("block_content".into());
    t.base = Some(BaseTable {
        field: "id".into(),
        access_query_tag: Some("block_content_access".into()),
    });
    t.join.push((
        "block_content".into(),
        JoinDef {
            left_field: "id".into(),
            field: "id".into(),
            extra: Vec::new(),
            kind: crate::query::JoinType::Left,
        },
    ));
    for (name, field_type) in [
        ("id", "integer"),
        ("type", "entity_reference"),
        ("langcode", "language"),
        ("info", "string"),
        ("changed", "changed"),
        ("reusable", "boolean"),
        ("default_langcode", "boolean"),
    ] {
        base_field(t, name, field_type);
    }
    if let Some(f) = t.fields.iter_mut().find(|(k, _)| k == "type") {
        f.1.filter = Some("bundle".into());
    }
    let b = data.table_mut("block_content");
    b.entity_type = Some("block_content".into());
    b.field_mut("operations").field = Some("entity_operations".into());
}

/// `CommentViewsData::getViewsData()` (the parts the `comment` admin view
/// uses): the data table as base table
/// (`comment_access`: no core alter), the author relationship, the
/// `commented_entity` field without a relationship, the `comment` table
/// with the bulk form and the operations, and the statistics table joined
/// to `node_field_data` (the node is the only host with comment fields).
pub fn comment_views_data(data: &mut ViewsData) {
    let t = data.table_mut("comment_field_data");
    t.entity_type = Some("comment".into());
    t.base = Some(BaseTable {
        field: "cid".into(),
        access_query_tag: Some("comment_access".into()),
    });
    t.join.push((
        "comment".into(),
        JoinDef {
            left_field: "cid".into(),
            field: "cid".into(),
            extra: Vec::new(),
            kind: crate::query::JoinType::Left,
        },
    ));
    for (name, field_type) in [
        ("cid", "integer"),
        ("comment_type", "entity_reference"),
        ("langcode", "language"),
        ("subject", "string"),
        ("name", "string"),
        ("mail", "email"),
        ("homepage", "uri"),
        ("hostname", "string"),
        ("created", "created"),
        ("changed", "changed"),
        ("status", "boolean"),
        ("entity_id", "entity_reference"),
        ("entity_type", "string"),
        ("field_name", "string"),
        ("default_langcode", "boolean"),
    ] {
        base_field(t, name, field_type);
    }
    if let Some(f) = t.fields.iter_mut().find(|(k, _)| k == "comment_type") {
        f.1.filter = Some("bundle".into());
    }
    if let Some(f) = t.fields.iter_mut().find(|(k, _)| k == "entity_id") {
        f.1.field = Some("commented_entity".into());
    }
    let uid = base_field(t, "uid", "entity_reference");
    uid.relationship = Some(RelationshipDef {
        id: "standard".into(),
        base: "users_field_data".into(),
        base_field: "uid".into(),
        ..RelationshipDef::default()
    });
    let pid = base_field(t, "pid", "entity_reference");
    pid.relationship = Some(RelationshipDef {
        id: "standard".into(),
        base: "comment_field_data".into(),
        base_field: "cid".into(),
        ..RelationshipDef::default()
    });
    // The relationship to each content entity type with comment fields
    // (only nodes in core): `entity_id` with `entity_type = 'node'` on the
    // comment table (`comments_recent`).
    t.field_mut("node").relationship = Some(RelationshipDef {
        id: "standard".into(),
        base: "node_field_data".into(),
        base_field: "nid".into(),
        relationship_field: Some("entity_id".into()),
        extra: vec![JoinExtra {
            field: "entity_type".into(),
            value: JoinExtraValue::Str("node".into()),
            table: Some("comment_field_data".into()),
        }],
        ..RelationshipDef::default()
    });
    let thread = t.field_mut("thread");
    thread.field = Some("comment_depth".into());
    thread.sort = Some("comment_thread".into());
    let c = data.table_mut("comment");
    c.entity_type = Some("comment".into());
    for (name, id) in [
        ("comment_bulk_form", "comment_bulk_form"),
        ("operations", "entity_operations"),
        ("approve_comment", "comment_link_approve"),
        ("replyto_comment", "comment_link_reply"),
    ] {
        c.field_mut(name).field = Some(id.into());
    }
    let s = data.table_mut("comment_entity_statistics");
    s.join.push((
        "node_field_data".into(),
        JoinDef {
            left_field: "nid".into(),
            field: "entity_id".into(),
            extra: vec![JoinExtra {
                field: "entity_type".into(),
                value: JoinExtraValue::Str("node".into()),
                table: None,
            }],
            kind: crate::query::JoinType::Left,
        },
    ));
    for (name, field, filter, sort) in [
        (
            "last_comment_timestamp",
            "comment_last_timestamp",
            "date",
            "date",
        ),
        (
            "last_comment_name",
            "comment_ces_last_comment_name",
            "",
            "comment_ces_last_comment_name",
        ),
        ("comment_count", "numeric", "numeric", "standard"),
        (
            "last_updated",
            "comment_ces_last_updated",
            "comment_ces_last_updated",
            "comment_ces_last_updated",
        ),
    ] {
        let f = s.field_mut(name);
        f.field = Some(field.into());
        f.filter = (!filter.is_empty()).then(|| filter.into());
        f.sort = Some(sort.into());
    }
}

inventory::submit! {
    ViewsDataRegistration { module: "comment", build: comment_views_data }
}

inventory::submit! {
    ViewsDataRegistration { module: "block_content", build: block_content_views_data }
}

/// `MediaViewsData::getViewsData()` (the parts the `media` view uses): the data table as base table (`media_access`),
/// the `media` table with the bulk form and operations fields, the
/// `status_extra` filter (`media_status`).
pub fn media_views_data(data: &mut ViewsData) {
    let m = data.table_mut("media");
    m.entity_type = Some("media".into());
    for (name, id) in [
        ("media_bulk_form", "bulk_form"),
        ("operations", "entity_operations"),
        // EntityViewsData: the link fields and `rendered_entity`;
        // MediaLibraryViewsHooks::viewsDataAlter(): the selection field.
        ("edit_media", "entity_link_edit"),
        ("delete_media", "entity_link_delete"),
        ("rendered_entity", "rendered_entity"),
        ("media_library_select_form", "media_library_select_form"),
    ] {
        m.field_mut(name).field = Some(id.into());
    }
    let t = data.table_mut("media_field_data");
    t.entity_type = Some("media".into());
    t.base = Some(BaseTable {
        field: "mid".into(),
        access_query_tag: Some("media_access".into()),
    });
    t.join.push((
        "media".into(),
        JoinDef {
            left_field: "mid".into(),
            field: "mid".into(),
            extra: Vec::new(),
            kind: crate::query::JoinType::Left,
        },
    ));
    for (name, field_type) in [
        ("mid", "integer"),
        ("bundle", "entity_reference"),
        ("langcode", "language"),
        ("status", "boolean"),
        ("uid", "entity_reference"),
        ("name", "string"),
        ("created", "created"),
        ("changed", "changed"),
        ("default_langcode", "boolean"),
    ] {
        base_field(t, name, field_type);
    }
    if let Some(f) = t.fields.iter_mut().find(|(k, _)| k == "bundle") {
        f.1.filter = Some("bundle".into());
    }
    // The image base field `thumbnail`: `thumbnail__target_id`.
    let thumb = base_field(t, "thumbnail__target_id", "integer");
    thumb.entity_field = Some("thumbnail".into());
    thumb.field = Some("field".into());
    let extra = t.field_mut("status_extra");
    extra.filter = Some("media_status".into());
}

inventory::submit! {
    ViewsDataRegistration { module: "media", build: media_views_data }
}

/// `FileViewsData::getViewsData()` (the parts the `files` view uses): the
/// `file_managed` base table with the `fid` relationship to `file_usage`
/// and the `file_fid` argument, the `file_status` filter, and the
/// `file_usage` table joined to `file_managed` with its `type`, `module`,
/// `id`, `count` and `entity_label` fields. The `casted_int_field_join`s of
/// `file_usage` to the other entity tables are not ported.
pub fn file_views_data(data: &mut ViewsData) {
    let t = data.table_mut("file_managed");
    t.entity_type = Some("file".into());
    t.base = Some(BaseTable {
        field: "fid".into(),
        access_query_tag: None,
    });
    for (name, field_type) in [
        ("fid", "integer"),
        ("uuid", "string"),
        ("langcode", "language"),
        ("uid", "entity_reference"),
        ("filename", "string"),
        ("uri", "string"),
        ("filemime", "string"),
        ("filesize", "integer"),
        ("status", "boolean"),
        ("created", "created"),
        ("changed", "changed"),
    ] {
        base_field(t, name, field_type);
    }
    let fid = t.field_mut("fid");
    fid.argument = Some("file_fid".into());
    fid.relationship = Some(RelationshipDef {
        id: "standard".into(),
        base: "file_usage".into(),
        base_field: "fid".into(),
        ..RelationshipDef::default()
    });
    t.field_mut("status").filter = Some("file_status".into());

    let u = data.table_mut("file_usage");
    u.join.push((
        "file_managed".into(),
        JoinDef {
            left_field: "fid".into(),
            field: "fid".into(),
            extra: Vec::new(),
            kind: crate::query::JoinType::Left,
        },
    ));
    for (name, field, filter, argument) in [
        ("module", "standard", "string", "string"),
        ("type", "standard", "string", "string"),
        ("id", "numeric", "numeric", "numeric"),
        ("count", "numeric", "numeric", ""),
    ] {
        let f = u.field_mut(name);
        f.field = Some(field.into());
        f.filter = Some(filter.into());
        f.sort = Some("standard".into());
        f.argument = (!argument.is_empty()).then(|| argument.into());
    }
    let label = u.field_mut("entity_label");
    label.real_field = Some("id".into());
    label.field = Some("entity_label".into());
}

inventory::submit! {
    ViewsDataRegistration { module: "file", build: file_views_data }
}

inventory::submit! {
    ViewsDataRegistration { module: "node", build: node_views_data }
}

inventory::submit! {
    ViewsDataRegistration { module: "dblog", build: dblog_views_data }
}

inventory::submit! {
    ViewsDataRegistration { module: "taxonomy", build: taxonomy_views_data }
}

inventory::submit! {
    ViewsDataRegistration { module: "user", build: user_views_data }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn node_data_has_the_author_relationship() {
        let data = ViewsData::collect();
        let rel = data
            .field("node_field_data", "uid")
            .and_then(|f| f.relationship.clone())
            .unwrap();
        assert_eq!(rel.base, "users_field_data");
        assert_eq!(
            data.table("users_field_data")
                .and_then(|t| t.entity_type.clone())
                .as_deref(),
            Some("user")
        );
        assert!(
            data.field("node_field_data", "status")
                .unwrap()
                .filter_use_equal
        );
    }
}
