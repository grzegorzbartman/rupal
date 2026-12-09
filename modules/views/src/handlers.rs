//! Views handlers: fields, filters, sorts, relationships and areas of the
//! ported plugin IDs. A handler is the config item (`id`, `table`, `field`,
//! `relationship`, `plugin_id`, options) plus the typed behavior of its
//! plugin ID ([`FilterPlugin`], [`SortPlugin`], ...). An unported plugin ID
//! is an error, never a silent no-op.

use rupal_database::{Args, CondValue, Value as DbValue, escape_like};
use rupal_php_compat::{PhpArray, Value};

use crate::ViewsError;
use crate::data::ViewsData;
use crate::query::{Join, JoinType, SqlQuery, substitute};

fn text(a: &PhpArray, key: &str) -> String {
    a.get(key)
        .and_then(rupal_typed_data::php::to_string)
        .unwrap_or_default()
}

fn sub(a: &PhpArray, key: &str) -> PhpArray {
    match a.get(key) {
        Some(Value::Array(x)) => x.clone(),
        _ => PhpArray::new(),
    }
}

fn truthy(v: Option<&Value>) -> bool {
    v.is_some_and(rupal_typed_data::php::to_bool)
}

/// The config item of one handler (`$display->getOption($type)[$id]`).
#[derive(Debug, Clone)]
pub struct HandlerItem {
    /// `id`.
    pub id: String,
    /// `table`.
    pub table: String,
    /// `field`.
    pub field: String,
    /// `relationship` (`none`).
    pub relationship: String,
    /// `plugin_id`.
    pub plugin_id: String,
    /// All options of the item.
    pub options: PhpArray,
    /// `realField`: the views data `real field` or the field.
    pub real_field: String,
    /// `tableAlias` after `ensureMyTable()`.
    pub table_alias: Option<String>,
}

impl HandlerItem {
    /// The item of a config array.
    pub fn from_options(id: &str, options: &PhpArray, data: &ViewsData) -> Self {
        let table = text(options, "table");
        let field = text(options, "field");
        let relationship = match text(options, "relationship") {
            r if r.is_empty() => "none".to_owned(),
            r => r,
        };
        let real_field = data
            .field(&table, &field)
            .and_then(|f| f.real_field.clone())
            .unwrap_or_else(|| field.clone());
        Self {
            id: id.to_owned(),
            table,
            field,
            relationship,
            plugin_id: text(options, "plugin_id"),
            options: options.clone(),
            real_field,
            table_alias: None,
        }
    }

    /// `ensureMyTable()`.
    ///
    /// # Errors
    ///
    /// No join to the handler's table.
    pub fn ensure_my_table(
        &mut self,
        query: &mut SqlQuery,
        data: &ViewsData,
    ) -> Result<String, ViewsError> {
        if let Some(a) = &self.table_alias {
            return Ok(a.clone());
        }
        let alias = query.ensure_table(data, &self.table, &self.relationship)?;
        self.table_alias = Some(alias.clone());
        Ok(alias)
    }

    /// `options.group` (the where group, default 1).
    pub fn group(&self) -> i64 {
        self.options
            .get("group")
            .map_or(1, rupal_typed_data::php::to_int)
    }

    /// An option as text.
    pub fn text(&self, key: &str) -> String {
        text(&self.options, key)
    }
}

// ---------------------------------------------------------------------------
// Filters.
// ---------------------------------------------------------------------------

/// The ported filter plugins.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterPlugin {
    /// `string` (`StringFilter`).
    String,
    /// `bundle` (`Bundle`, an `in_operator`).
    Bundle,
    /// `in_operator`.
    InOperator,
    /// `boolean` (`BooleanOperator`).
    Boolean,
    /// `language` (`LanguageFilter`): only on multilingual sites.
    Language,
    /// `node_status` (`Drupal\node\Plugin\views\filter\Status`).
    NodeStatus,
    /// `media_status` (`Drupal\media\Plugin\views\filter\Status`).
    MediaStatus,
    /// `combine` (`Combine`: `CONCAT_WS()` of fields).
    Combine,
    /// `user_roles` (`Drupal\user\Plugin\views\filter\Roles`, many to one).
    UserRoles,
    /// `user_permissions` (`Drupal\user\Plugin\views\filter\Permissions`).
    UserPermissions,
    /// `numeric` (`NumericFilter`, simple operators).
    Numeric,
    /// `dblog_types` (`DblogTypes`, an `in_operator` with the logged
    /// message types as options).
    DblogTypes,
    /// `file_status` (`Drupal\file\Plugin\views\filter\Status`: an
    /// `in_operator` with the options Temporary and Permanent).
    FileStatus,
    /// `latest_translation_affected_revision`
    /// (`LatestTranslationAffectedRevision`: the latest revision of each
    /// translation that affected it, a `table formula` join).
    LatestTranslationAffectedRevision,
    /// `moderation_state_filter` (content_moderation's
    /// `ModerationStateFilter`: an `in_operator` on the moderation state
    /// of the revision, options `<workflow>-<state>` in one group per
    /// workflow).
    ModerationState,
    /// `date` (`Date`: a numeric filter on timestamps with `strtotime()`
    /// values, `date` or `offset` from the request time).
    Date,
    /// `user_name` (`Drupal\user\Plugin\views\filter\Name`: an
    /// `in_operator` on user IDs).
    UserName,
    /// `user_current` (`Current`: the row's user is, or is not, the
    /// current user).
    UserCurrent,
    /// `taxonomy_index_tid` (`TaxonomyIndexTid`: a many-to-one filter on
    /// term IDs).
    TaxonomyIndexTid,
    /// `many_to_one` (`ManyToOne`).
    ManyToOne,
    /// `list_field` (`ListField`: a many-to-one filter on the allowed
    /// values of a list field).
    ListField,
}

impl FilterPlugin {
    /// The plugin of an ID.
    ///
    /// # Errors
    ///
    /// An unported plugin.
    pub fn from_id(id: &str) -> Result<Self, ViewsError> {
        Ok(match id {
            "string" => Self::String,
            "bundle" => Self::Bundle,
            "in_operator" => Self::InOperator,
            "boolean" => Self::Boolean,
            "language" => Self::Language,
            "node_status" => Self::NodeStatus,
            "media_status" => Self::MediaStatus,
            "combine" => Self::Combine,
            "user_roles" => Self::UserRoles,
            "user_permissions" => Self::UserPermissions,
            "numeric" => Self::Numeric,
            "dblog_types" => Self::DblogTypes,
            "file_status" => Self::FileStatus,
            "latest_translation_affected_revision" => Self::LatestTranslationAffectedRevision,
            "moderation_state_filter" => Self::ModerationState,
            "date" => Self::Date,
            "user_name" => Self::UserName,
            "user_current" => Self::UserCurrent,
            "taxonomy_index_tid" => Self::TaxonomyIndexTid,
            "many_to_one" => Self::ManyToOne,
            "list_field" => Self::ListField,
            other => return Err(ViewsError::NotPorted(format!("filter plugin {other}"))),
        })
    }
}

/// What the filters need from the site.
#[derive(Debug, Clone, Default)]
pub struct FilterEnv {
    /// `isMultilingual()`.
    pub multilingual: bool,
    /// The options of the `language` filter (`LanguageFilter::
    /// getValueOptions()`).
    pub languages: Vec<(String, String)>,
    /// Bundle options of the base entity type (`id`, label), sorted by label.
    pub bundles: Vec<(String, String)>,
    /// `hasImplementations('node_grants')`.
    pub node_grants: bool,
    /// `views_query_substitutions` (`***CURRENT_USER***` => `1`, ...).
    pub substitutions: Vec<(String, String)>,
    /// The roles without `anonymous` and `authenticated` (ID, label) in
    /// weight order (`user_role_names(TRUE)`).
    pub roles: Vec<(String, String)>,
    /// The permissions of each role (ID, `is_admin`, permissions).
    pub role_permissions: Vec<(String, bool, Vec<String>)>,
    /// The permission options (module name, machine name, title), sorted.
    pub permissions: Vec<(String, String, String)>,
    /// The options of `in_operator` filters whose views data names an
    /// `options callback`, and of `dblog_types`: (table, field, options).
    pub field_options: Vec<FieldOptions>,
    /// The `content_moderation` workflows (`moderation_state_filter`).
    pub moderation_workflows: Vec<ModerationWorkflowInfo>,
    /// The request facts of the date filters and the default arguments.
    pub request: RequestFacts,
}

/// The request facts that the date handlers and the default argument
/// plugins read.
#[derive(Debug, Clone, Default)]
pub struct RequestFacts {
    /// The current user (`current_user`).
    pub uid: u64,
    /// The current user's roles (the `role` access plugin).
    pub roles: Vec<String>,
    /// `getRequestTime()` (`***CURRENT_TIME***`, the `date` default).
    pub now: i64,
    /// `getTimezoneOffset()`: the offset of the request's time zone in
    /// seconds (the date formulas).
    pub timezone_offset: i64,
    /// The request's time zone (`date()` of the default arguments).
    pub timezone: String,
    /// The request path (`raw`).
    pub path: String,
    /// The route's `node` parameter (`node`, `user`, `node_created`).
    pub node: Option<RouteNode>,
    /// The route's `user` parameter (`user`).
    pub user: Option<i64>,
}

/// The node of the route (`$route_match->getParameter('node')`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RouteNode {
    /// `id()`.
    pub nid: i64,
    /// `getOwnerId()`.
    pub uid: i64,
    /// `getCreatedTime()`.
    pub created: i64,
    /// `getChangedTime()`.
    pub changed: i64,
}

/// The value options of one filter field: (table, field, options).
pub type FieldOptions = (String, String, Vec<(String, String)>);

/// A `content_moderation` workflow as the moderation state handlers read
/// it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModerationWorkflowInfo {
    /// The workflow ID.
    pub id: String,
    /// `label()`.
    pub label: String,
    /// `getStates()`: (state ID, label) by weight, then label.
    pub states: Vec<(String, String)>,
    /// `type_settings.entity_types`: (entity type, bundle).
    pub bundles: Vec<(String, String)>,
}

/// `ModerationStateJoinViewsHandlerTrait::ensureMyTable()`: joins the
/// revision table of `content_moderation_state` to the handler's table
/// (the node revision ID, entity type, ID and langcode) and returns its
/// alias (`content_moderation_state`, then `content_moderation_state_1`).
///
/// # Errors
///
/// No join to the handler's table.
pub fn ensure_moderation_state_table(
    item: &mut HandlerItem,
    query: &mut SqlQuery,
    data: &ViewsData,
) -> Result<String, ViewsError> {
    if let Some(a) = &item.table_alias {
        return Ok(a.clone());
    }
    let left = query.ensure_table(data, &item.table, &item.relationship)?;
    let entity_type = data
        .table(&item.table)
        .and_then(|t| t.entity_type.clone())
        .unwrap_or_else(|| "node".into());
    if entity_type != "node" {
        return Err(ViewsError::NotPorted(format!(
            "moderation state of {entity_type}"
        )));
    }
    let join = Join {
        table: "content_moderation_state_field_revision".into(),
        field: "content_entity_revision_id".into(),
        left_table: left,
        left_field: "vid".into(),
        kind: JoinType::Left,
        extra: vec![
            crate::data::JoinExtra {
                field: "content_entity_type_id".into(),
                value: crate::data::JoinExtraValue::Str(entity_type),
                table: None,
            },
            crate::data::JoinExtra {
                field: "content_entity_id".into(),
                value: crate::data::JoinExtraValue::LeftField("nid".into()),
                table: None,
            },
            crate::data::JoinExtra {
                field: "langcode".into(),
                value: crate::data::JoinExtraValue::LeftField("langcode".into()),
                table: None,
            },
        ],
        extra_or: false,
        left_formula: None,
        formula: None,
    };
    let alias = query.add_relationship(
        "content_moderation_state",
        "content_moderation_state",
        join,
        "content_moderation_state_field_revision",
    );
    item.table_alias = Some(alias.clone());
    Ok(alias)
}

/// One filter handler.
#[derive(Debug, Clone)]
pub struct Filter {
    /// The config item.
    pub item: HandlerItem,
    /// The plugin.
    pub plugin: FilterPlugin,
    /// `operator`.
    pub operator: String,
    /// `value` (string, or the selected options of an `in` filter).
    pub value: Value,
    /// `use_equal` of the views data (boolean filters).
    pub use_equal: bool,
    /// The field handlers of a `combine` filter's `fields` option (set by
    /// the executable before `query()`).
    pub combine_fields: Vec<HandlerItem>,
}

/// A form error of the exposed form: the view is not executed
/// (`build_info['abort']`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExposedError {
    /// The element (`type`).
    pub element: String,
    /// The message.
    pub message: String,
}

impl Filter {
    /// The filter of a config item.
    ///
    /// # Errors
    ///
    /// An unported plugin.
    pub fn new(item: HandlerItem, data: &ViewsData) -> Result<Self, ViewsError> {
        let plugin = FilterPlugin::from_id(&item.plugin_id)?;
        let use_equal = data
            .field(&item.table, &item.field)
            .is_some_and(|f| f.filter_use_equal);
        Ok(Self {
            // A config item without `operator` (the wizard stores filters
            // without merging their defaults) gets the plugin's
            // `defineOptions()` default.
            operator: match item.text("operator") {
                o if o.is_empty() => match plugin {
                    FilterPlugin::Bundle
                    | FilterPlugin::InOperator
                    | FilterPlugin::Language
                    | FilterPlugin::ModerationState => "in".to_owned(),
                    FilterPlugin::UserRoles
                    | FilterPlugin::UserPermissions
                    | FilterPlugin::TaxonomyIndexTid
                    | FilterPlugin::ManyToOne
                    | FilterPlugin::ListField => "or".to_owned(),
                    FilterPlugin::UserName => "in".to_owned(),
                    _ => "=".to_owned(),
                },
                o => o,
            },
            value: item.options.get("value").cloned().unwrap_or(Value::Null),
            plugin,
            use_equal,
            combine_fields: Vec::new(),
            item,
        })
    }

    /// `access()`: the language filter needs a multilingual site.
    pub fn access(&self, env: &FilterEnv) -> bool {
        self.plugin != FilterPlugin::Language || env.multilingual
    }

    /// `isExposed()`.
    pub fn is_exposed(&self) -> bool {
        truthy(self.item.options.get("exposed"))
    }

    /// `isAGroup()`.
    pub fn is_grouped(&self) -> bool {
        self.is_exposed() && truthy(self.item.options.get("is_grouped"))
    }

    /// The identifier of the exposed element (`expose.identifier`, or
    /// `group_info.identifier` of a grouped filter).
    pub fn identifier(&self) -> String {
        if self.is_grouped() {
            text(&sub(&self.item.options, "group_info"), "identifier")
        } else {
            text(&sub(&self.item.options, "expose"), "identifier")
        }
    }

    /// The options of an exposed select (`key` => label), without "- Any -".
    pub fn value_options(&self, env: &FilterEnv) -> Vec<(String, String)> {
        if self.is_grouped() {
            return sub(&sub(&self.item.options, "group_info"), "group_items")
                .iter()
                .map(|(k, v)| {
                    let label = match v {
                        Value::Array(a) => text(a, "title"),
                        _ => String::new(),
                    };
                    (
                        String::from_utf8_lossy(&k.to_php_string()).into_owned(),
                        label,
                    )
                })
                .collect();
        }
        match self.plugin {
            FilterPlugin::Bundle => env.bundles.clone(),
            FilterPlugin::Language => env.languages.clone(),
            FilterPlugin::UserRoles => env.roles.clone(),
            FilterPlugin::InOperator | FilterPlugin::DblogTypes => env
                .field_options
                .iter()
                .find(|(t, f, _)| *t == self.item.table && *f == self.item.field)
                .map(|(_, _, o)| o.clone())
                .unwrap_or_default(),
            FilterPlugin::UserPermissions => env
                .permissions
                .iter()
                .map(|(_, k, v)| (k.clone(), v.clone()))
                .collect(),
            // ModerationStateFilter::getValueOptions() flattened, then
            // reduceValueOptions() of an exposed filter with `reduce`.
            FilterPlugin::ModerationState => self
                .moderation_options(env)
                .into_iter()
                .flat_map(|(_, options)| options)
                .collect(),
            // Status::getValueOptions() (FileInterface::STATUS_PERMANENT).
            FilterPlugin::FileStatus => vec![
                (
                    "0".into(),
                    rupal_string_translation::translate("Temporary", "").into_owned(),
                ),
                (
                    "1".into(),
                    rupal_string_translation::translate("Permanent", "").into_owned(),
                ),
            ],
            _ => Vec::new(),
        }
    }

    /// `ModerationStateFilter::getValueOptions()`: one group per workflow
    /// that moderates the view's entity type (its label), the options
    /// `<workflow>-<state>`; with `expose.reduce` only the configured
    /// values (`reduceValueOptions()`).
    fn moderation_options(&self, env: &FilterEnv) -> Vec<(String, Vec<(String, String)>)> {
        let reduce = self.is_exposed() && truthy(sub(&self.item.options, "expose").get("reduce"));
        let configured: Vec<String> = match self.item.options.get("value") {
            Some(Value::Array(a)) => a
                .iter()
                .filter_map(|(_, v)| rupal_typed_data::php::to_string(v))
                .collect(),
            _ => Vec::new(),
        };
        env.moderation_workflows
            .iter()
            .filter(|w| w.bundles.iter().any(|(t, _)| t == "node"))
            .map(|w| {
                let options = w
                    .states
                    .iter()
                    .map(|(id, label)| (format!("{}-{id}", w.id), label.clone()))
                    .filter(|(k, _)| !reduce || configured.contains(k))
                    .collect::<Vec<_>>();
                (w.label.clone(), options)
            })
            .filter(|(_, options)| !options.is_empty())
            .collect()
    }

    /// The `#options` of the exposed select: [`Self::value_options`], with
    /// the permissions in one optgroup per module.
    pub fn select_options(&self, env: &FilterEnv) -> PhpArray {
        let mut out = PhpArray::new();
        if self.plugin == FilterPlugin::ModerationState && !self.is_grouped() {
            for (label, options) in self.moderation_options(env) {
                let mut group = PhpArray::new();
                for (k, v) in options {
                    group.insert(k.as_str(), Value::str(&v));
                }
                out.insert(label.as_str(), Value::Array(group));
            }
            return out;
        }
        if self.plugin == FilterPlugin::UserPermissions && !self.is_grouped() {
            for (module, k, v) in &env.permissions {
                let group = match out.get_mut(module.as_str()) {
                    Some(Value::Array(g)) => g,
                    _ => {
                        out.insert(module.as_str(), Value::Array(PhpArray::new()));
                        match out.get_mut(module.as_str()) {
                            Some(Value::Array(g)) => g,
                            _ => continue,
                        }
                    }
                };
                group.insert(k.as_str(), Value::str(v));
            }
            return out;
        }
        for (k, v) in self.value_options(env) {
            out.insert(
                rupal_php_compat::ArrayKey::php(k.as_bytes()),
                Value::str(&v),
            );
        }
        out
    }

    /// `acceptExposedInput()` (with `convertExposedInput()` for a grouped
    /// filter): `Ok(true)` when the input applies the filter, `Ok(false)`
    /// when it is empty or "All", an error for an option that is not
    /// allowed (form validation).
    ///
    /// # Errors
    ///
    /// The "not allowed" form error.
    pub fn accept_exposed_input(
        &mut self,
        input: &[(String, String)],
        env: &FilterEnv,
    ) -> Result<bool, ExposedError> {
        if !self.is_exposed() {
            return Ok(true);
        }
        let identifier = self.identifier();
        let value = input
            .iter()
            .find(|(k, _)| *k == identifier)
            .map(|(_, v)| v.clone());
        let not_allowed = |label: &str, v: &str| ExposedError {
            element: identifier.clone(),
            message: format!(
                "The submitted value <em class=\"placeholder\">{v}</em> in the <em class=\"placeholder\">{label}</em> element is not allowed."
            ),
        };
        if self.is_grouped() {
            let Some(v) = value.filter(|v| !v.is_empty() && v != "All") else {
                return Ok(false);
            };
            let items = sub(&sub(&self.item.options, "group_info"), "group_items");
            let Some(Value::Array(selected)) =
                items.get(rupal_php_compat::ArrayKey::php(v.as_bytes()))
            else {
                let label = text(&sub(&self.item.options, "group_info"), "label");
                return Err(not_allowed(&label, &v));
            };
            self.operator = text(selected, "operator");
            self.value = selected.get("value").cloned().unwrap_or(Value::Null);
            return Ok(true);
        }
        let multiple = truthy(sub(&self.item.options, "expose").get("multiple"));
        if multiple
            && matches!(
                self.plugin,
                FilterPlugin::InOperator
                    | FilterPlugin::DblogTypes
                    | FilterPlugin::Bundle
                    | FilterPlugin::FileStatus
            )
        {
            // InOperator::acceptExposedInput() with `multiple`: the selected
            // options (none: the filter does not apply).
            let values: Vec<String> = input
                .iter()
                .filter(|(k, v)| *k == identifier && !v.is_empty())
                .map(|(_, v)| v.clone())
                .collect();
            if values.is_empty() {
                return Ok(false);
            }
            let options = self.value_options(env);
            let mut selected = PhpArray::new();
            for v in values {
                if !options.iter().any(|(k, _)| *k == v) {
                    return Err(not_allowed(&identifier, &v));
                }
                selected.insert(v.as_str(), Value::str(&v));
            }
            self.value = Value::Array(selected);
            return Ok(true);
        }
        match self.plugin {
            // Date::acceptExposedInput(): an empty input takes the
            // configured offset value.
            FilterPlugin::Date | FilterPlugin::Numeric => {
                let mut current = match &self.value {
                    Value::Array(a) => a.clone(),
                    v => {
                        let mut a = PhpArray::new();
                        a.insert("value", v.clone());
                        a
                    }
                };
                let configured = current.clone();
                let two = matches!(self.operator.as_str(), "between" | "not between");
                let get = |k: &str| {
                    let key = format!("{identifier}[{k}]");
                    input
                        .iter()
                        .find(|(n, _)| *n == key)
                        .map(|(_, v)| v.clone())
                };
                let given = if two {
                    (get("min"), get("max"))
                } else {
                    (value.or_else(|| get("value")), None)
                };
                // FormBuilder::doBuildForm(): an element without input (the
                // view's first request, the Views UI preview) gets its
                // `#default_value`, the configured value.
                let given = match given {
                    (None, None) if !two => (Some(text(&configured, "value")), None),
                    (None, None) => (
                        Some(text(&configured, "min")),
                        Some(text(&configured, "max")),
                    ),
                    other => other,
                };
                let offset = text(&configured, "type") == "offset";
                if two {
                    let (min, max) = (given.0.unwrap_or_default(), given.1.unwrap_or_default());
                    if min.is_empty() || max.is_empty() {
                        if self.plugin == FilterPlugin::Date
                            && offset
                            && (!text(&configured, "min").is_empty()
                                || !text(&configured, "max").is_empty())
                        {
                            return Ok(true);
                        }
                        return Ok(false);
                    }
                    current.insert("min", Value::str(&min));
                    current.insert("max", Value::str(&max));
                } else {
                    let v = given.0.unwrap_or_default();
                    if v.is_empty() {
                        if self.plugin == FilterPlugin::Date
                            && offset
                            && !text(&configured, "value").is_empty()
                        {
                            return Ok(true);
                        }
                        return Ok(false);
                    }
                    current.insert("value", Value::str(&v));
                }
                self.value = Value::Array(current);
                Ok(true)
            }
            FilterPlugin::TaxonomyIndexTid
            | FilterPlugin::ManyToOne
            | FilterPlugin::ListField
            | FilterPlugin::UserName => {
                let Some(v) = value.filter(|v| !v.is_empty() && v != "All") else {
                    return Ok(false);
                };
                let options = self.value_options(env);
                if !options.is_empty() && !options.iter().any(|(k, _)| *k == v) {
                    return Err(not_allowed(&identifier, &v));
                }
                let mut selected = PhpArray::new();
                selected.insert(v.as_str(), Value::str(&v));
                self.value = Value::Array(selected);
                Ok(true)
            }
            FilterPlugin::Bundle
            | FilterPlugin::InOperator
            | FilterPlugin::DblogTypes
            | FilterPlugin::FileStatus
            | FilterPlugin::Language
            | FilterPlugin::UserRoles
            | FilterPlugin::UserPermissions
            | FilterPlugin::ModerationState => {
                let Some(v) = value.filter(|v| !v.is_empty() && v != "All") else {
                    return Ok(false);
                };
                if !self.value_options(env).iter().any(|(k, _)| *k == v) {
                    return Err(not_allowed(&identifier, &v));
                }
                let mut selected = PhpArray::new();
                selected.insert(v.as_str(), Value::str(&v));
                self.value = Value::Array(selected);
                Ok(true)
            }
            _ => {
                let v = value.unwrap_or_else(|| {
                    self.item
                        .options
                        .get("value")
                        .and_then(rupal_typed_data::php::to_string)
                        .unwrap_or_default()
                });
                if v.is_empty() {
                    return Ok(false);
                }
                self.value = Value::str(&v);
                Ok(true)
            }
        }
    }

    /// `query()`.
    ///
    /// # Errors
    ///
    /// An unported operator.
    pub fn query(
        &mut self,
        query: &mut SqlQuery,
        data: &ViewsData,
        env: &FilterEnv,
    ) -> Result<(), ViewsError> {
        let group = self.item.group();
        match self.plugin {
            // LatestTranslationAffectedRevision::query(): the subquery of
            // the latest translation-affected revision of each entity and
            // language, joined to the revision base table, and the
            // condition on the base table.
            FilterPlugin::LatestTranslationAffectedRevision => {
                let base = if self.item.relationship == "none" {
                    query.base_table.clone()
                } else {
                    query
                        .relationship_alias(&self.item.relationship)
                        .map(str::to_owned)
                        .ok_or_else(|| {
                            ViewsError::Config(format!(
                                "no relationship {}",
                                self.item.relationship
                            ))
                        })?
                };
                let entity_type = data
                    .table(&self.item.table)
                    .and_then(|t| t.entity_type.clone())
                    .unwrap_or_default();
                if entity_type != "node" {
                    return Err(ViewsError::NotPorted(format!(
                        "latest_translation_affected_revision of {entity_type}"
                    )));
                }
                let (id, revision) = ("nid", "vid");
                let extra = |field: &str| crate::data::JoinExtra {
                    field: field.into(),
                    value: crate::data::JoinExtraValue::LeftField(field.into()),
                    table: None,
                };
                let join = Join {
                    table: base.clone(),
                    field: id.into(),
                    left_table: base.clone(),
                    left_field: id.into(),
                    kind: JoinType::Inner,
                    extra: vec![extra(revision), extra("langcode")],
                    extra_or: false,
                    left_formula: None,
                    formula: Some(
                        crate::query::JoinFormula::LatestTranslationAffectedRevision {
                            table: base.clone(),
                            id: id.into(),
                            revision: revision.into(),
                        },
                    ),
                };
                query.add_table_join(&base, join);
                query.add_where(
                    group,
                    &format!("{base}.revision_translation_affected"),
                    CondValue::One(DbValue::Str("1".into())),
                    "=",
                );
            }
            // ModerationStateFilter::opSimple(): the workflow and state of
            // the joined moderation state, limited to the bundles that the
            // chosen workflows moderate (the bundle of the entity base table
            // `node`, joined to a revision table).
            FilterPlugin::ModerationState => {
                let values: Vec<String> = match &self.value {
                    Value::Array(a) => a
                        .iter()
                        .filter_map(|(_, v)| rupal_typed_data::php::to_string(v))
                        .collect(),
                    v => rupal_typed_data::php::to_string(v).into_iter().collect(),
                };
                if values.is_empty() {
                    return Ok(());
                }
                if !matches!(self.operator.as_str(), "in" | "not in") {
                    return Err(ViewsError::NotPorted(format!(
                        "moderation state operator {}",
                        self.operator
                    )));
                }
                let alias = ensure_moderation_state_table(&mut self.item, query, data)?;
                let mut workflow_ids: Vec<String> = Vec::new();
                for v in &values {
                    let id = v.split('-').next().unwrap_or_default().to_owned();
                    if !workflow_ids.contains(&id) {
                        workflow_ids.push(id);
                    }
                }
                // getBundleInfo('node') order: the bundle IDs.
                let mut bundles: Vec<String> = env
                    .moderation_workflows
                    .iter()
                    .filter(|w| workflow_ids.contains(&w.id))
                    .flat_map(|w| w.bundles.iter())
                    .filter(|(t, _)| t == "node")
                    .map(|(_, b)| b.clone())
                    .collect();
                bundles.sort();
                bundles.dedup();
                if bundles.is_empty() {
                    query.add_where_expression(group, "1 = 0", Args::new());
                    return Ok(());
                }
                let left = query.ensure_table(data, &self.item.table, &self.item.relationship)?;
                let base_alias = if self.item.table == "node_field_revision" {
                    let join = Join {
                        table: "node".into(),
                        field: "nid".into(),
                        left_table: left.clone(),
                        left_field: "nid".into(),
                        kind: JoinType::Inner,
                        extra: Vec::new(),
                        extra_or: false,
                        left_formula: None,
                        formula: None,
                    };
                    query.add_relationship("node", "node", join, &left)
                } else if self.item.relationship == "none" {
                    self.item.table.clone()
                } else {
                    query
                        .relationship_alias(&self.item.relationship)
                        .map_or_else(|| self.item.table.clone(), str::to_owned)
                };
                let operator = if self.operator == "in" { "=" } else { "<>" };
                let mut field = rupal_database::Condition::new("OR");
                for v in &values {
                    let (workflow, state) = v.split_once('-').unwrap_or((v.as_str(), ""));
                    let mut and = rupal_database::Condition::new("AND");
                    and.condition(
                        format!("{alias}.workflow"),
                        CondValue::One(DbValue::Str(workflow.into())),
                        "=",
                    );
                    and.condition(
                        format!("{alias}.{}", self.item.real_field),
                        CondValue::One(DbValue::Str(state.into())),
                        operator,
                    );
                    field.group(and);
                }
                let mut bundle_condition = rupal_database::Condition::new("AND");
                bundle_condition.condition(
                    format!("{base_alias}.type"),
                    CondValue::List(bundles.into_iter().map(DbValue::Str).collect()),
                    "IN",
                );
                bundle_condition.group(field);
                query.add_where_condition(group, bundle_condition);
            }
            // Date::opSimple()/opBetween(): `strtotime($value, 0)`, from the
            // request time for `offset` values.
            FilterPlugin::Date => {
                let t = self.item.ensure_my_table(query, data)?;
                let field = format!("{t}.{}", self.item.real_field);
                let v = match &self.value {
                    Value::Array(a) => a.clone(),
                    _ => PhpArray::new(),
                };
                let offset = text(&v, "type") == "offset";
                let time = |key: &str| {
                    let n = crate::date_sql::strtotime(&text(&v, key), 0).unwrap_or(0);
                    if offset {
                        format!("{}{n:+}", env.request.now)
                    } else {
                        n.to_string()
                    }
                };
                match self.operator.as_str() {
                    "between" | "not between" => {
                        let op = self.operator.to_uppercase();
                        let (a, b) = (time("min"), time("max"));
                        query.add_where_expression(
                            group,
                            &format!("{field} {op} {a} AND {b}"),
                            Args::new(),
                        );
                    }
                    "<" | "<=" | "=" | "!=" | ">=" | ">" => {
                        let value = time("value");
                        let op = &self.operator;
                        query.add_where_expression(
                            group,
                            &format!("{field} {op} {value}"),
                            Args::new(),
                        );
                    }
                    "empty" => query.add_where(group, &field, CondValue::None, "IS NULL"),
                    "not empty" => query.add_where(group, &field, CondValue::None, "IS NOT NULL"),
                    "regular_expression" | "not_regular_expression" => {
                        let op = if self.operator == "regular_expression" {
                            "REGEXP"
                        } else {
                            "NOT REGEXP"
                        };
                        query.add_where(
                            group,
                            &field,
                            CondValue::One(DbValue::Str(text(&v, "value"))),
                            op,
                        );
                    }
                    other => return Err(ViewsError::NotPorted(format!("date operator {other}"))),
                }
            }
            // Name: InOperator on the user IDs.
            FilterPlugin::UserName => {
                let t = self.item.ensure_my_table(query, data)?;
                let field = format!("{t}.{}", self.item.real_field);
                match self.operator.as_str() {
                    "empty" => query.add_where(group, &field, CondValue::None, "IS NULL"),
                    "not empty" => query.add_where(group, &field, CondValue::None, "IS NOT NULL"),
                    "in" | "not in" => {
                        let values: Vec<DbValue> = match &self.value {
                            Value::Array(a) => a
                                .iter()
                                .map(|(_, v)| crate::many_to_one::db_value(v))
                                .collect(),
                            _ => Vec::new(),
                        };
                        if !values.is_empty() {
                            let op = if self.operator == "in" {
                                "IN"
                            } else {
                                "NOT IN"
                            };
                            query.add_where(group, &field, CondValue::List(values), op);
                        }
                    }
                    other => {
                        return Err(ViewsError::NotPorted(format!("user name operator {other}")));
                    }
                }
            }
            // Current::query(): `<field> = ***CURRENT_USER***` (or `<>`) in
            // an OR group; the placeholder value is substituted.
            FilterPlugin::UserCurrent => {
                let t = self.item.ensure_my_table(query, data)?;
                let field = format!("{t}.{} ", self.item.real_field);
                let op = if self.value_truthy() { "=" } else { "<>" };
                let mut or = rupal_database::Condition::new("OR");
                or.condition(
                    field,
                    CondValue::One(DbValue::Str(env.request.uid.to_string())),
                    op,
                );
                query.add_where_condition(group, or);
            }
            FilterPlugin::TaxonomyIndexTid | FilterPlugin::ManyToOne | FilterPlugin::ListField => {
                match self.operator.as_str() {
                    "empty" | "not empty" => {
                        let t = self.item.ensure_my_table(query, data)?;
                        let op = if self.operator == "empty" {
                            "IS NULL"
                        } else {
                            "IS NOT NULL"
                        };
                        query.add_where(
                            group,
                            &format!("{t}.{}", self.item.real_field),
                            CondValue::None,
                            op,
                        );
                    }
                    "or" | "and" | "not" => {
                        // ManyToOne::opHelper(): the values without zeros.
                        let values: Vec<DbValue> = match &self.value {
                            Value::Array(a) => a
                                .iter()
                                .map(|(_, v)| v)
                                .filter(|v| {
                                    !matches!(v, Value::Int(0))
                                        && rupal_typed_data::php::to_string(v).as_deref()
                                            != Some("0")
                                })
                                .map(crate::many_to_one::db_value)
                                .collect(),
                            _ => Vec::new(),
                        };
                        let operator = match self.operator.as_str() {
                            "or" => crate::many_to_one::Operator::Or,
                            "and" => crate::many_to_one::Operator::And,
                            _ => crate::many_to_one::Operator::Not,
                        };
                        let helper = crate::many_to_one::ManyToOne {
                            operator,
                            values,
                            reduce_duplicates: truthy(self.item.options.get("reduce_duplicates")),
                            group,
                            has_group: true,
                        };
                        helper.add_filter(&mut self.item, query, data)?;
                    }
                    other => {
                        return Err(ViewsError::NotPorted(format!(
                            "many to one operator {other}"
                        )));
                    }
                }
            }
            FilterPlugin::NodeStatus => {
                if env.node_grants {
                    return Ok(());
                }
                let t = self.item.ensure_my_table(query, data)?;
                let snippet = format!(
                    "{t}.status = 1 OR ({t}.uid = ***CURRENT_USER*** AND ***CURRENT_USER*** <> 0 AND ***VIEW_OWN_UNPUBLISHED_NODES*** = 1) OR ***BYPASS_NODE_ACCESS*** = 1"
                );
                query.add_where_expression(
                    group,
                    &substitute(&snippet, &env.substitutions),
                    Args::new(),
                );
            }
            // Drupal\media\Plugin\views\filter\Status::query() (without
            // content_moderation's `***VIEW_ANY_UNPUBLISHED_NODES***`).
            FilterPlugin::MediaStatus => {
                let t = self.item.ensure_my_table(query, data)?;
                let snippet = format!(
                    "{t}.status = 1 OR ({t}.uid = ***CURRENT_USER*** AND ***CURRENT_USER*** <> 0 AND ***VIEW_OWN_UNPUBLISHED_MEDIA*** = 1) OR ***ADMINISTER_MEDIA*** = 1"
                );
                query.add_where_expression(
                    group,
                    &substitute(&snippet, &env.substitutions),
                    Args::new(),
                );
            }
            // LanguageFilter: InOperator with the `***LANGUAGE_*` values
            // replaced at query time (views_views_query_substitutions()).
            FilterPlugin::Language => {
                let t = self.item.ensure_my_table(query, data)?;
                let field = format!("{t}.{}", self.item.real_field);
                let values: Vec<DbValue> = match &self.value {
                    Value::Array(a) => a
                        .iter()
                        .filter_map(|(_, v)| rupal_typed_data::php::to_string(v))
                        .map(|v| {
                            let v = env
                                .substitutions
                                .iter()
                                .find(|(k, _)| *k == v)
                                .map_or(v, |(_, s)| s.clone());
                            DbValue::Str(v)
                        })
                        .collect(),
                    _ => Vec::new(),
                };
                if values.is_empty() {
                    return Ok(());
                }
                let op = match self.operator.as_str() {
                    "in" => "IN",
                    "not in" => "NOT IN",
                    other => return Err(ViewsError::NotPorted(format!("in operator {other}"))),
                };
                query.add_where(group, &field, CondValue::List(values), op);
            }
            FilterPlugin::Combine => {
                // Combine::query() with opContains(): the fields of the
                // `fields` option (the view's field handlers' tables).
                if self.operator != "contains" {
                    return Err(ViewsError::NotPorted(format!(
                        "combine operator {}",
                        self.operator
                    )));
                }
                // `$field->ensureMyTable()` of each field handler: the
                // table alias of its relationship
                // (`users_field_data_comment_field_data.name`).
                let mut columns = Vec::new();
                for h in &mut self.combine_fields {
                    let t = h.ensure_my_table(query, data)?;
                    columns.push(format!("{t}.{}", h.real_field));
                }
                if columns.is_empty() {
                    return Ok(());
                }
                // One field: no CONCAT_WS.
                let expression = if columns.len() == 1 {
                    columns.join("")
                } else {
                    format!("CONCAT_WS(' ', {})", columns.join(", ' ', "))
                };
                let placeholder = format!(":{}_{}", self.item.table, self.item.field);
                let v = rupal_typed_data::php::to_string(&self.value).unwrap_or_default();
                let mut args = Args::new();
                args.add(placeholder.clone(), format!("%{}%", escape_like(&v)));
                query.add_where_expression(
                    group,
                    &format!("{expression} LIKE {placeholder}"),
                    args,
                );
            }
            FilterPlugin::UserRoles | FilterPlugin::UserPermissions => {
                let mut values: Vec<String> = match &self.value {
                    Value::Array(a) => a
                        .iter()
                        .filter_map(|(_, v)| rupal_typed_data::php::to_string(v))
                        .collect(),
                    _ => Vec::new(),
                };
                if self.plugin == FilterPlugin::UserPermissions {
                    // Permissions::query(): the roles with the permission.
                    let mut rids = Vec::new();
                    for p in &values {
                        for (rid, admin, perms) in &env.role_permissions {
                            if (*admin || perms.contains(p)) && !rids.contains(rid) {
                                rids.push(rid.clone());
                            }
                        }
                    }
                    values = rids;
                }
                // ManyToOne::opHelper() (Roles and Permissions are
                // many-to-one filters).
                let operator = match self.operator.as_str() {
                    "and" => crate::many_to_one::Operator::And,
                    "not" | "not in" => crate::many_to_one::Operator::Not,
                    _ => crate::many_to_one::Operator::Or,
                };
                let helper = crate::many_to_one::ManyToOne {
                    operator,
                    values: values.into_iter().map(DbValue::Str).collect(),
                    reduce_duplicates: truthy(self.item.options.get("reduce_duplicates")),
                    group,
                    has_group: true,
                };
                helper.add_filter(&mut self.item, query, data)?;
            }
            FilterPlugin::Numeric => {
                let t = self.item.ensure_my_table(query, data)?;
                let field = format!("{t}.{}", self.item.real_field);
                let v = match &self.value {
                    Value::Array(a) => a
                        .get("value")
                        .and_then(rupal_typed_data::php::to_string)
                        .unwrap_or_default(),
                    other => rupal_typed_data::php::to_string(other).unwrap_or_default(),
                };
                let part = |k: &str| match &self.value {
                    Value::Array(a) => text(a, k),
                    _ => String::new(),
                };
                let numeric = |s: &str| crate::handlers::php_is_numeric(s);
                match self.operator.as_str() {
                    "<" | "<=" | "=" | "!=" | ">=" | ">" => {
                        let op = self.operator.clone();
                        query.add_where(group, &field, CondValue::One(DbValue::Str(v)), &op);
                    }
                    // opBetween().
                    "between" | "not between" => {
                        let (min, max) = (part("min"), part("max"));
                        let between = self.operator == "between";
                        if numeric(&min) && numeric(&max) {
                            let op = if between { "BETWEEN" } else { "NOT BETWEEN" };
                            query.add_where(
                                group,
                                &field,
                                CondValue::List(vec![DbValue::Str(min), DbValue::Str(max)]),
                                op,
                            );
                        } else if numeric(&min) {
                            query.add_where(
                                group,
                                &field,
                                CondValue::One(DbValue::Str(min)),
                                if between { ">=" } else { "<" },
                            );
                        } else if numeric(&max) {
                            query.add_where(
                                group,
                                &field,
                                CondValue::One(DbValue::Str(max)),
                                if between { "<=" } else { ">" },
                            );
                        }
                    }
                    "empty" => query.add_where(group, &field, CondValue::None, "IS NULL"),
                    "not empty" => query.add_where(group, &field, CondValue::None, "IS NOT NULL"),
                    "regular_expression" => {
                        query.add_where(group, &field, CondValue::One(DbValue::Str(v)), "REGEXP")
                    }
                    "not_regular_expression" => query.add_where(
                        group,
                        &field,
                        CondValue::One(DbValue::Str(v)),
                        "NOT REGEXP",
                    ),
                    other => {
                        return Err(ViewsError::NotPorted(format!("numeric operator {other}")));
                    }
                }
            }
            FilterPlugin::Boolean => {
                let t = self.item.ensure_my_table(query, data)?;
                let field = format!("{t}.{}", self.item.real_field);
                let not = matches!(self.operator.as_str(), "!=" | "<>");
                let op = if not { "<>" } else { "=" };
                let empty = !self.value_truthy();
                // queryOpBoolean().
                let (value, op) = match (empty, self.use_equal, not) {
                    (true, _, _) => (0, op),
                    (false, true, false) => (1, "="),
                    (false, true, true) => (0, "="),
                    (false, false, _) => (1, op),
                };
                query.add_where(group, &field, CondValue::One(DbValue::Int(value)), op);
            }
            FilterPlugin::Bundle
            | FilterPlugin::InOperator
            | FilterPlugin::DblogTypes
            | FilterPlugin::FileStatus => {
                let t = self.item.ensure_my_table(query, data)?;
                let field = format!("{t}.{}", self.item.real_field);
                let values: Vec<DbValue> = match &self.value {
                    Value::Array(a) => a
                        .iter()
                        .filter_map(|(_, v)| rupal_typed_data::php::to_string(v))
                        .map(DbValue::Str)
                        .collect(),
                    _ => Vec::new(),
                };
                if values.is_empty() {
                    return Ok(());
                }
                let op = match self.operator.as_str() {
                    "in" => "IN",
                    "not in" => "NOT IN",
                    other => return Err(ViewsError::NotPorted(format!("in operator {other}"))),
                };
                query.add_where(group, &field, CondValue::List(values), op);
            }
            FilterPlugin::String => {
                let t = self.item.ensure_my_table(query, data)?;
                let field = format!("{t}.{}", self.item.real_field);
                let v = rupal_typed_data::php::to_string(&self.value).unwrap_or_default();
                let like = |pattern: String| CondValue::One(DbValue::Str(pattern));
                let e = escape_like(&v);
                match self.operator.as_str() {
                    "=" => query.add_where(group, &field, CondValue::One(DbValue::Str(v)), "="),
                    "!=" => query.add_where(group, &field, CondValue::One(DbValue::Str(v)), "!="),
                    "contains" => query.add_where(group, &field, like(format!("%{e}%")), "LIKE"),
                    "starts" => query.add_where(group, &field, like(format!("{e}%")), "LIKE"),
                    "ends" => query.add_where(group, &field, like(format!("%{e}")), "LIKE"),
                    "not" => query.add_where(group, &field, like(format!("%{e}%")), "NOT LIKE"),
                    "not_starts" => {
                        query.add_where(group, &field, like(format!("{e}%")), "NOT LIKE")
                    }
                    "not_ends" => query.add_where(group, &field, like(format!("%{e}")), "NOT LIKE"),
                    // opContainsWord(): a LIKE per word (`"..."` is one
                    // phrase), OR for `word`, AND for `allwords`, in a
                    // nested condition group.
                    "word" | "allwords" => {
                        let conditions: Vec<(String, CondValue, String)> = contains_words(&v)
                            .into_iter()
                            .map(|w| {
                                (
                                    field.clone(),
                                    like(format!("%{}%", escape_like(&w))),
                                    "LIKE".to_owned(),
                                )
                            })
                            .collect();
                        if !conditions.is_empty() {
                            let conjunction = if self.operator == "word" { "OR" } else { "AND" };
                            query.add_where_group(group, conjunction, conditions);
                        }
                    }
                    // opShorterThan()/opLongerThan(): `LENGTH()` with an integer.
                    "shorterthan" | "longerthan" => {
                        let placeholder =
                            query.placeholder(&format!("{}_{}", self.item.table, self.item.field));
                        let op = if self.operator == "shorterthan" {
                            "<"
                        } else {
                            ">"
                        };
                        let mut args = Args::new();
                        args.add(
                            placeholder.clone(),
                            rupal_typed_data::php::to_int(&self.value),
                        );
                        query.add_where_expression(
                            group,
                            &format!("LENGTH({field}) {op} {placeholder}"),
                            args,
                        );
                    }
                    "regular_expression" => {
                        query.add_where(group, &field, CondValue::One(DbValue::Str(v)), "REGEXP")
                    }
                    "not_regular_expression" => query.add_where(
                        group,
                        &field,
                        CondValue::One(DbValue::Str(v)),
                        "NOT REGEXP",
                    ),
                    // The `empty` operators exist only for views data with
                    // `allow empty`: without it there is no method, no
                    // condition (FilterPluginBase::operators()).
                    "empty" | "not empty" => {}
                    other => {
                        return Err(ViewsError::NotPorted(format!("string operator {other}")));
                    }
                }
            }
        }
        Ok(())
    }

    fn value_truthy(&self) -> bool {
        // PHP empty(): '', '0', 0, NULL, [] are empty.
        match &self.value {
            Value::Array(a) => !a.is_empty(),
            v => rupal_typed_data::php::to_bool(v),
        }
    }
}

// ---------------------------------------------------------------------------
// Sorts.
// ---------------------------------------------------------------------------

/// One sort handler (`standard`, `date` with granularity `second`).
#[derive(Debug, Clone)]
pub struct Sort {
    /// The config item.
    pub item: HandlerItem,
}

impl Sort {
    /// `isExposed()`.
    #[must_use]
    pub fn is_exposed(&self) -> bool {
        self.item
            .options
            .get("exposed")
            .is_some_and(rupal_typed_data::php::to_bool)
    }

    /// `expose.field_identifier`.
    #[must_use]
    pub fn field_identifier(&self) -> String {
        match self.item.options.get("expose") {
            Some(Value::Array(e)) => e
                .get("field_identifier")
                .and_then(rupal_typed_data::php::to_string)
                .unwrap_or_default(),
            _ => String::new(),
        }
    }

    /// The sort of a config item.
    ///
    /// # Errors
    ///
    /// An unported plugin or granularity.
    pub fn new(item: HandlerItem) -> Result<Self, ViewsError> {
        match item.plugin_id.as_str() {
            "standard" | "random" => {}
            "date" => {
                let g = item.text("granularity");
                if !matches!(
                    g.as_str(),
                    "" | "second" | "minute" | "hour" | "day" | "week" | "month" | "year"
                ) {
                    return Err(ViewsError::NotPorted(format!("date sort granularity {g}")));
                }
            }
            other => return Err(ViewsError::NotPorted(format!("sort plugin {other}"))),
        }
        Ok(Self { item })
    }

    /// `query()`: `addOrderBy($tableAlias, $realField, $order)`.
    ///
    /// # Errors
    ///
    /// No join to the table.
    pub fn query(
        &mut self,
        query: &mut SqlQuery,
        data: &ViewsData,
        env: &FilterEnv,
    ) -> Result<(), ViewsError> {
        // Random::query(): `addOrderBy('rand')`.
        if self.item.plugin_id == "random" {
            query.add_order_random();
            return Ok(());
        }
        let t = self.item.ensure_my_table(query, data)?;
        let order = match self.item.text("order") {
            o if o.is_empty() => "ASC".to_owned(),
            o => o,
        };
        // Date::query(): the granularity's date format as a formula field.
        if self.item.plugin_id == "date" {
            let granularity = self.item.text("granularity");
            let format = match granularity.as_str() {
                "minute" => Some("YmdHi"),
                "hour" => Some("YmdH"),
                "day" => Some("Ymd"),
                "week" => Some("W"),
                "month" => Some("Ym"),
                "year" => Some("Y"),
                _ => None,
            };
            if let Some(format) = format {
                let field = crate::date_sql::mysql_date_field(
                    &format!("{t}.{}", self.item.real_field),
                    env.request.timezone_offset,
                );
                let formula = crate::date_sql::mysql_date_format(&field, format);
                let alias = format!("{t}_{}_{granularity}", self.item.field);
                query.add_order_by_formula(&formula, &order, &alias);
                query.mysql_only = true;
                return Ok(());
            }
        }
        let field = self.item.real_field.clone();
        query.add_order_by(Some(&t), Some(&field), &order, "");
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Relationships.
// ---------------------------------------------------------------------------

/// One relationship handler (`standard`).
#[derive(Debug, Clone)]
pub struct Relationship {
    /// The config item.
    pub item: HandlerItem,
    /// The table it joins.
    pub base: String,
    /// The joined column.
    pub base_field: String,
    /// The `extra` conditions of the views data.
    pub extra: Vec<crate::data::JoinExtra>,
    /// The views data definition (`entity_reverse`: the field table).
    pub def: crate::data::RelationshipDef,
    /// The alias after `query()`.
    pub alias: Option<String>,
}

impl Relationship {
    /// The relationship of a config item.
    ///
    /// # Errors
    ///
    /// An unported plugin or no relationship in the views data.
    pub fn new(item: HandlerItem, data: &ViewsData) -> Result<Self, ViewsError> {
        let def = data
            .field(&item.table, &item.field)
            .and_then(|f| f.relationship.clone())
            .ok_or_else(|| {
                ViewsError::Config(format!("no relationship {}.{}", item.table, item.field))
            })?;
        // An item without `plugin_id` (the `fid` relationship of the
        // `files` view) takes the views data's handler ID.
        let plugin = if item.plugin_id.is_empty() {
            def.id.clone()
        } else {
            item.plugin_id.clone()
        };
        let plugin = plugin.as_str();
        if !matches!(plugin, "standard" | "entity_reverse" | "node_term_data") {
            return Err(ViewsError::NotPorted(format!(
                "relationship plugin {plugin}"
            )));
        }
        let mut item = item;
        item.plugin_id = plugin.to_owned();
        // RelationshipPluginBase::init(): `relationship field`.
        if let Some(f) = def.relationship_field.clone() {
            item.real_field = f;
        }
        Ok(Self {
            base: def.base.clone(),
            base_field: def.base_field.clone(),
            extra: def.extra.clone(),
            def,
            item,
            alias: None,
        })
    }

    /// `RelationshipPluginBase::query()`.
    ///
    /// # Errors
    ///
    /// No join to the relationship's table.
    pub fn query(&mut self, query: &mut SqlQuery, data: &ViewsData) -> Result<(), ViewsError> {
        let left = self.item.ensure_my_table(query, data)?;
        let required = truthy(self.item.options.get("required"));
        let kind = if required {
            JoinType::Inner
        } else {
            JoinType::Left
        };
        match self.item.plugin_id.as_str() {
            // NodeTermData::query(): the terms through `taxonomy_index`, or
            // a subquery of the terms of the chosen vocabularies.
            "node_term_data" => {
                let vids: Vec<String> = match self.item.options.get("vids") {
                    Some(Value::Array(v)) => v
                        .iter()
                        .map(|(_, x)| x)
                        .filter(|x| rupal_typed_data::php::to_bool(x))
                        .filter_map(rupal_typed_data::php::to_string)
                        .collect(),
                    _ => Vec::new(),
                };
                let join = if vids.is_empty() {
                    let index_join =
                        query.views_join(data, "taxonomy_index", &self.item.relationship)?;
                    let index = query.add_table(
                        "taxonomy_index",
                        &self.item.relationship,
                        index_join,
                        None,
                    )?;
                    Join {
                        table: "taxonomy_term_field_data".into(),
                        field: "tid".into(),
                        left_table: index,
                        left_field: "tid".into(),
                        kind,
                        extra: Vec::new(),
                        extra_or: false,
                        left_formula: None,
                        formula: None,
                    }
                } else {
                    Join {
                        table: "taxonomy_term_field_data".into(),
                        field: "nid".into(),
                        left_table: left,
                        left_field: "nid".into(),
                        kind,
                        extra: Vec::new(),
                        extra_or: false,
                        left_formula: None,
                        formula: Some(crate::query::JoinFormula::NodeTermData {
                            vids,
                            inner: required,
                        }),
                    }
                };
                let alias = format!("taxonomy_term_field_data_{}", self.item.table);
                let alias =
                    query.add_relationship(&self.item.id, &alias, join, "taxonomy_term_field_data");
                self.alias = Some(alias);
                return Ok(());
            }
            // EntityReverse::query(): the field table, then the entity.
            "entity_reverse" => {
                let field_table = self.def.field_table.clone().unwrap_or_default();
                let base_field = data
                    .table(&self.item.table)
                    .and_then(|t| t.base.as_ref())
                    .map(|b| b.field.clone())
                    .unwrap_or_default();
                let first = Join {
                    table: field_table.clone(),
                    field: self.def.field_field.clone(),
                    left_table: left,
                    left_field: base_field,
                    kind,
                    extra: self.extra.clone(),
                    extra_or: false,
                    left_formula: None,
                    formula: None,
                };
                let first_alias =
                    query.add_table(&field_table, &self.item.relationship, first, None)?;
                let second = Join {
                    table: self.base.clone(),
                    field: self.base_field.clone(),
                    left_table: first_alias,
                    left_field: "entity_id".into(),
                    kind,
                    extra: Vec::new(),
                    extra_or: false,
                    left_formula: None,
                    formula: None,
                };
                let alias = format!("{}_{}", self.def.field_name, self.item.table);
                let alias = query.add_relationship(&self.item.id, &alias, second, &self.base);
                if let Some(tag) = data
                    .table(&self.base)
                    .and_then(|t| t.base.as_ref())
                    .and_then(|b| b.access_query_tag.clone())
                {
                    query.add_tag(&tag);
                }
                self.alias = Some(alias);
                return Ok(());
            }
            _ => {}
        }
        let join = Join {
            table: self.base.clone(),
            field: self.base_field.clone(),
            left_table: left,
            left_field: self.item.real_field.clone(),
            extra: self.extra.clone(),
            extra_or: false,
            left_formula: None,
            formula: None,
            kind: if truthy(self.item.options.get("required")) {
                JoinType::Inner
            } else {
                JoinType::Left
            },
        };
        let alias = format!("{}_{}", self.base, self.item.table);
        let alias = query.add_relationship(&self.item.id, &alias, join, &self.base);
        if let Some(tag) = data
            .table(&self.base)
            .and_then(|t| t.base.as_ref())
            .and_then(|b| b.access_query_tag.clone())
        {
            query.add_tag(&tag);
        }
        self.alias = Some(alias);
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Fields.
// ---------------------------------------------------------------------------

/// The ported field plugins.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldPlugin {
    /// `field` (`EntityField`).
    EntityField,
    /// `field_language` (`FieldLanguage`): only on multilingual sites.
    FieldLanguage,
    /// `node_bulk_form` (`NodeBulkForm`).
    NodeBulkForm,
    /// `bulk_form` (`BulkForm`: the media view).
    BulkForm,
    /// `entity_operations` (`EntityOperations`).
    EntityOperations,
    /// `user_bulk_form` (`UserBulkForm`).
    UserBulkForm,
    /// `user_roles` (`Drupal\user\Plugin\views\field\Roles`, a prerender list).
    UserRoles,
    /// `custom` (`Custom`: the rewrite text only).
    Custom,
    /// `standard` (`FieldPluginBase`: the column value, escaped).
    Standard,
    /// `machine_name` (`MachineName`: the value's label from the options
    /// callback of the views data).
    MachineName,
    /// `date` (`Date`: the timestamp in a date format).
    Date,
    /// `dblog_message` (`DblogMessage`: the message with its variables).
    DblogMessage,
    /// `dblog_operations` (`DblogOperations`: the link column, admin XSS
    /// filtered).
    DblogOperations,
    /// `comment_bulk_form` (`CommentBulkForm`).
    CommentBulkForm,
    /// `commented_entity` (`CommentedEntity`: an `EntityField` on
    /// `entity_id` that loads the host entities).
    CommentedEntity,
    /// `entity_link_edit` (`EntityLinkEdit`: the edit form link with the
    /// destination).
    EntityLinkEdit,
    /// `entity_link_delete` (`EntityLinkDelete`).
    EntityLinkDelete,
    /// `rendered_entity` (`RenderedEntity`: the entity in a view mode).
    RenderedEntity,
    /// `media_library_select_form` (`MediaLibrarySelectForm`: the
    /// selection checkbox of the media library widget displays).
    MediaLibrarySelectForm,
    /// `numeric` (`NumericField`: the column value with precision,
    /// separators, prefix and suffix; the aggregated `SUM()` of the
    /// `files` view).
    Numeric,
    /// `entity_label` (`EntityLabel`: the label of the entity named by an
    /// ID and an entity type column, `file_usage` of the `files` view).
    EntityLabel,
    /// `counter` (`Counter`: the row number from `counter_start`, after
    /// the rows of the previous pages).
    Counter,
    /// `boolean` (`Boolean`: the column as yes/no, true/false, ... or the
    /// custom texts).
    Boolean,
    /// `markup` (`Markup`: the column as processed text in the format of
    /// the definition).
    Markup,
    /// `url` (`Url`: the column as a link or as text).
    Url,
    /// `dropbutton` (`Dropbutton`: the links of other fields).
    Dropbutton,
    /// `entity_link` (`EntityLink`: the canonical link of the row entity).
    EntityLink,
}

impl FieldPlugin {
    /// A bulk form field (`BulkForm`).
    #[must_use]
    pub fn is_bulk_form(self) -> bool {
        matches!(
            self,
            Self::NodeBulkForm | Self::UserBulkForm | Self::CommentBulkForm | Self::BulkForm
        )
    }

    /// `hasFormElements()`: a field with `viewsForm()` (the bulk forms and
    /// `MediaLibrarySelectForm`).
    pub fn has_form_elements(self) -> bool {
        self.is_bulk_form() || matches!(self, Self::MediaLibrarySelectForm)
    }
}

/// One field handler.
#[derive(Debug, Clone)]
pub struct Field {
    /// The config item (with the defaults of [`Field::fill_defaults()`]).
    pub item: HandlerItem,
    /// The plugin.
    pub plugin: FieldPlugin,
    /// `$this->field_alias` after `query()` (the column alias in the
    /// result row), for the plugins that add their column.
    pub field_alias: Option<String>,
    /// `$this->aliases`: column => alias of the additional fields.
    pub aliases: Vec<(String, String)>,
    /// `$this->definition['format']` of a `markup` field with a fixed
    /// format (set by `query()`).
    pub markup_format: Option<String>,
}

/// The views data title of a field (`$this->definition['title']`), the
/// default label of a field under a table style. Set by the Views UI
/// module, which carries the views data labels; unset, such a label stays empty.
pub static FIELD_TITLE: std::sync::OnceLock<fn(&str, &str) -> Option<String>> =
    std::sync::OnceLock::new();

impl Field {
    /// `FieldPluginBase::defineOptions()` defaults of the display options
    /// a field item added through the Views UI does not store (PHP's
    /// `unpackOptions()` at init): the element options and, under a style
    /// with `defaultFieldLabels` (table), the label.
    pub fn fill_defaults(&mut self, table_style: bool) {
        let o = &mut self.item.options;
        // Custom::defineOptions(): the rewrite is always on, an empty
        // rewrite is not hidden.
        if self.plugin == FieldPlugin::Custom {
            if !o.contains_key("hide_alter_empty") {
                o.insert("hide_alter_empty", Value::Bool(false));
            }
            let alter = rupal_form::php::arr_mut(o, "alter");
            if !alter.contains_key("alter_text") {
                alter.insert("alter_text", Value::Bool(true));
            }
        }
        for (k, v) in [
            ("exclude", Value::Bool(false)),
            ("element_type", Value::str("")),
            ("element_class", Value::str("")),
            ("element_label_type", Value::str("")),
            ("element_label_class", Value::str("")),
            ("element_label_colon", Value::Bool(true)),
            ("element_wrapper_type", Value::str("")),
            ("element_wrapper_class", Value::str("")),
            ("element_default_classes", Value::Bool(true)),
            ("empty", Value::str("")),
            ("hide_empty", Value::Bool(false)),
            ("empty_zero", Value::Bool(false)),
            ("hide_alter_empty", Value::Bool(true)),
        ] {
            if !o.contains_key(k) {
                o.insert(k, v);
            }
        }
        if !o.contains_key("label") {
            let label = if table_style {
                FIELD_TITLE
                    .get()
                    .and_then(|f| f(&self.item.table, &self.item.field))
                    .unwrap_or_default()
            } else {
                String::new()
            };
            o.insert("label", Value::str(&label));
        }
    }

    /// The field of a config item.
    ///
    /// # Errors
    ///
    /// An unported plugin.
    pub fn new(item: HandlerItem) -> Result<Self, ViewsError> {
        let plugin = match item.plugin_id.as_str() {
            "field" => FieldPlugin::EntityField,
            // TermName: an EntityField (`convert_spaces` off).
            "term_name" => FieldPlugin::EntityField,
            "field_language" => FieldPlugin::FieldLanguage,
            "node_bulk_form" => FieldPlugin::NodeBulkForm,
            "bulk_form" => FieldPlugin::BulkForm,
            "entity_operations" => FieldPlugin::EntityOperations,
            "user_bulk_form" => FieldPlugin::UserBulkForm,
            "user_roles" => FieldPlugin::UserRoles,
            "custom" => FieldPlugin::Custom,
            "standard" => FieldPlugin::Standard,
            "machine_name" => FieldPlugin::MachineName,
            "date" => FieldPlugin::Date,
            "dblog_message" => FieldPlugin::DblogMessage,
            "dblog_operations" => FieldPlugin::DblogOperations,
            "comment_bulk_form" => FieldPlugin::CommentBulkForm,
            "commented_entity" => FieldPlugin::CommentedEntity,
            "entity_link_edit" => FieldPlugin::EntityLinkEdit,
            "entity_link_delete" => FieldPlugin::EntityLinkDelete,
            "rendered_entity" => FieldPlugin::RenderedEntity,
            "media_library_select_form" => FieldPlugin::MediaLibrarySelectForm,
            "numeric" => FieldPlugin::Numeric,
            "entity_label" => FieldPlugin::EntityLabel,
            "counter" => FieldPlugin::Counter,
            "boolean" => FieldPlugin::Boolean,
            "markup" => FieldPlugin::Markup,
            "url" => FieldPlugin::Url,
            "dropbutton" => FieldPlugin::Dropbutton,
            "entity_link" => FieldPlugin::EntityLink,
            other => return Err(ViewsError::NotPorted(format!("field plugin {other}"))),
        };
        Ok(Self {
            item,
            plugin,
            field_alias: None,
            aliases: Vec::new(),
            markup_format: None,
        })
    }

    /// `group_type` as an aggregation function (`sum`), `None` for
    /// `group`.
    fn group_function(&self) -> Option<String> {
        match self.item.text("group_type").as_str() {
            "" | "group" => None,
            f => Some(f.to_owned()),
        }
    }

    /// `$this->aliases[$column]`.
    #[must_use]
    pub fn alias(&self, column: &str) -> Option<&str> {
        self.aliases
            .iter()
            .find(|(c, _)| c == column)
            .map(|(_, a)| a.as_str())
    }

    /// `query($use_groupby)`: the columns that the plugins read from the
    /// result row. `FieldPluginBase::query()` (`standard`, `numeric`,
    /// `entity_label` with its `entity type field`), and
    /// `EntityField::query()` with aggregation: the group column(s) of the
    /// field. The other plugins add nothing (their rows are loaded by
    /// entity ID).
    ///
    /// # Errors
    ///
    /// No join to the table.
    pub fn query(
        &mut self,
        query: &mut SqlQuery,
        data: &ViewsData,
        use_groupby: bool,
    ) -> Result<(), ViewsError> {
        let function = self.group_function();
        match self.plugin {
            FieldPlugin::Standard
            | FieldPlugin::Numeric
            | FieldPlugin::EntityLabel
            | FieldPlugin::Boolean
            | FieldPlugin::Markup
            | FieldPlugin::Url
            | FieldPlugin::Date => {
                let t = self.item.ensure_my_table(query, data)?;
                let field = self.item.real_field.clone();
                self.field_alias = Some(query.add_field_fn(&t, &field, "", function.as_deref()));
                // Markup::init(): a format column of the definition is an
                // additional field.
                if self.plugin == FieldPlugin::Markup {
                    let def = data.field(&self.item.table, &self.item.field);
                    self.markup_format = def.and_then(|f| f.markup_format.clone());
                    if let Some(column) = def.and_then(|f| f.markup_format_field.clone()) {
                        let alias = query.add_field_fn(&t, &column, "", function.as_deref());
                        self.aliases.push(("format".into(), alias));
                    }
                }
                if self.plugin == FieldPlugin::EntityLabel {
                    // `entity type field` of the views data (`type`).
                    let alias = query.add_field_fn(&t, "type", "", function.as_deref());
                    self.aliases.push(("type".into(), alias));
                }
            }
            FieldPlugin::EntityField if use_groupby => {
                // The group column (`value`: the field's own column of a
                // base field in the shared table) and `group_columns`.
                let mut columns = Vec::new();
                let group_column = match self.item.text("group_column") {
                    c if c.is_empty() => "value".to_owned(),
                    c => c,
                };
                if group_column != "entity_id" {
                    columns.push(group_column);
                }
                if let Some(Value::Array(extra)) = self.item.options.get("group_columns") {
                    for (_, c) in extra.iter() {
                        if let Some(c) = rupal_typed_data::php::to_string(c)
                            && !columns.contains(&c)
                        {
                            columns.push(c);
                        }
                    }
                }
                let t = self.item.ensure_my_table(query, data)?;
                for column in columns {
                    // getFieldColumnName(): `<field>_<column>` in a
                    // dedicated field table (`node__field_tags`, the field's own column of a
                    // single-column base field.
                    let name = if self.item.table.contains("__") {
                        format!("{}_{column}", self.item.real_field)
                    } else if matches!(column.as_str(), "value" | "target_id") {
                        self.item.real_field.clone()
                    } else {
                        format!("{}__{column}", self.item.real_field)
                    };
                    let alias = query.add_field_fn(&t, &name, "", function.as_deref());
                    self.aliases.push((name, alias));
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// `access()`.
    pub fn access(&self, env: &FilterEnv) -> bool {
        self.plugin != FieldPlugin::FieldLanguage || env.multilingual
    }

    /// `clickSort($order)`: `EntityField` orders by the click sort column
    /// of its table (`node_field_data.title`); the bulk form and operations
    /// have no field alias, so they do not sort.
    ///
    /// # Errors
    ///
    /// No join to the table.
    pub fn click_sort(
        &mut self,
        query: &mut SqlQuery,
        data: &ViewsData,
        order: &str,
    ) -> Result<(), ViewsError> {
        if let Some(alias) = self.field_alias.clone() {
            // FieldPluginBase::clickSort(): the field's alias.
            query.add_order_by(None, None, order, &alias);
            return Ok(());
        }
        if matches!(
            self.plugin,
            FieldPlugin::Standard | FieldPlugin::MachineName | FieldPlugin::Date
        ) {
            // FieldPluginBase::clickSort(): the field's alias.
            let t = self.item.ensure_my_table(query, data)?;
            let column = self.item.real_field.clone();
            query.add_order_by(Some(&t), Some(&column), order, "");
            return Ok(());
        }
        if !matches!(
            self.plugin,
            FieldPlugin::EntityField | FieldPlugin::CommentedEntity
        ) {
            return Ok(());
        }
        // ModerationStateField::clickSort(): the state column of the joined
        // moderation state (the field's views data is
        // `moderation_state_field` whatever the item's plugin ID).
        if self.item.field == "moderation_state"
            && data
                .table(&self.item.table)
                .and_then(|t| t.entity_type.as_deref())
                == Some("node")
        {
            let alias = ensure_moderation_state_table(&mut self.item, query, data)?;
            query.add_order_by(None, None, order, &format!("{alias}.moderation_state"));
            return Ok(());
        }
        let t = self.item.ensure_my_table(query, data)?;
        // Base fields with one column store it under the field name
        // (`getFieldColumnName()` of the shared table); a column in the
        // query (aggregation) sorts by its alias.
        let column = self.item.real_field.clone();
        let target = self
            .alias(&column)
            .map_or_else(|| format!("{t}.{column}"), str::to_owned);
        query.add_order_by(None, None, order, &target);
        Ok(())
    }
}

/// An area handler (`header`, `footer`, `empty`).
#[derive(Debug, Clone)]
pub struct Area {
    /// The config item.
    pub item: HandlerItem,
}

impl Area {
    /// The area of a config item.
    ///
    /// # Errors
    ///
    /// An unported plugin.
    pub fn new(item: HandlerItem) -> Result<Self, ViewsError> {
        match item.plugin_id.as_str() {
            "text" | "text_custom" | "node_listing_empty" | "title" | "entity" | "display_link"
            | "result" | "messages" => Ok(Self { item }),
            other => Err(ViewsError::NotPorted(format!("area plugin {other}"))),
        }
    }
}

// ---------------------------------------------------------------------------
// Arguments (contextual filters).
// ---------------------------------------------------------------------------

/// The `argFormat` of the date arguments (`Date`, `FullDate`, ...).
#[must_use]
pub fn date_argument_format(plugin_id: &str) -> Option<&'static str> {
    Some(match plugin_id {
        "date" => "Y-m-d",
        "date_fulldate" => "Ymd",
        "date_year_month" => "Ym",
        "date_year" => "Y",
        "date_month" => "m",
        "date_day" => "d",
        "date_week" => "W",
        _ => return None,
    })
}

/// Days since 1970-01-01 of a proleptic Gregorian date (Howard Hinnant's
/// `days_from_civil`).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The aliases of an argument summary (`$this->base_alias`,
/// `$this->name_alias`, `$this->count_alias`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SummaryAliases {
    /// The argument value column.
    pub base_alias: String,
    /// The name column.
    pub name_alias: String,
    /// The `COUNT()` column (`num_records`).
    pub count_alias: String,
}

/// One argument handler (contextual filter).
#[derive(Debug, Clone)]
pub struct Argument {
    /// The config item.
    pub item: HandlerItem,
}

impl Argument {
    /// The argument of a config item.
    ///
    /// # Errors
    ///
    /// An unported plugin, or options that change the query in ways not
    /// ported (`add_table`, the string `case` options).
    pub fn new(item: HandlerItem) -> Result<Self, ViewsError> {
        // `node_nid` (`Nid`) is a `numeric` argument with a node title;
        // `entity_target_id` (`EntityArgument`) one with entity labels;
        // `node_type` (`Type`) a `string` argument with the type label.
        let id = item.plugin_id.as_str();
        if !matches!(
            id,
            "taxonomy_index_tid"
                | "many_to_one"
                | "numeric"
                | "node_nid"
                | "entity_target_id"
                | "string"
                | "node_type"
                | "file_fid"
                | "null"
        ) && date_argument_format(id).is_none()
        {
            return Err(ViewsError::NotPorted(format!("argument plugin {id}")));
        }
        if matches!(id, "string" | "node_type") {
            for key in ["case", "path_case"] {
                if !matches!(text(&item.options, key).as_str(), "" | "none") {
                    return Err(ViewsError::NotPorted(format!(
                        "string argument option {key}"
                    )));
                }
            }
        }
        if truthy(item.options.get("add_table")) {
            return Err(ViewsError::NotPorted("argument option add_table".into()));
        }
        Ok(Self { item })
    }

    /// `validate.type` (`entity:taxonomy_term`, `numeric`, `none`).
    pub fn validator(&self) -> String {
        if !truthy(self.item.options.get("specify_validation")) {
            return "none".into();
        }
        text(&sub(&self.item.options, "validate"), "type")
    }

    /// `validate.fail` (default `not found`).
    pub fn fail_action(&self) -> String {
        match text(&sub(&self.item.options, "validate"), "fail") {
            f if f.is_empty() => "not found".into(),
            f => f,
        }
    }

    /// `isException($arg)`: the exception value (`all`).
    pub fn is_exception(&self, value: &str) -> bool {
        let exception = match self.item.options.get("exception") {
            Some(Value::Array(e)) => text(e, "value"),
            _ => "all".into(),
        };
        !exception.is_empty() && exception == value
    }

    /// `NullArgument::validateArgument()`: `must_not_be` fails any value.
    pub fn null_fails(&self) -> bool {
        self.item.plugin_id == "null" && truthy(self.item.options.get("must_not_be"))
    }

    /// `summaryQuery()` (with `summaryNameField()` and `summaryBasics()`)
    /// of `defaultSummary()`: the argument's column or formula, its name
    /// column, `COUNT()` of the base field and the group by.
    ///
    /// # Errors
    ///
    /// No join to the table; a plugin without a ported summary.
    pub fn summary_query(
        &mut self,
        query: &mut SqlQuery,
        data: &ViewsData,
        env: &FilterEnv,
    ) -> Result<SummaryAliases, ViewsError> {
        let plugin = self.item.plugin_id.clone();
        let (base_alias, name_alias) = if let Some(format) = date_argument_format(&plugin) {
            // Formula::summaryQuery().
            let t = self.item.ensure_my_table(query, data)?;
            let field = crate::date_sql::mysql_date_field(
                &format!("{t}.{}", self.item.real_field),
                env.request.timezone_offset,
            );
            let formula = crate::date_sql::mysql_date_format(&field, format);
            query.mysql_only = true;
            let alias = query.add_field_formula(&formula, &self.item.field);
            (alias.clone(), alias)
        } else if matches!(plugin.as_str(), "string" | "node_type") {
            // StringArgument::summaryQuery().
            let t = self.item.ensure_my_table(query, data)?;
            let base = if truthy(self.item.options.get("glossary")) {
                let limit = self
                    .item
                    .options
                    .get("limit")
                    .map_or(0, rupal_typed_data::php::to_int);
                query.add_field_formula(
                    &format!("SUBSTRING({t}.{}, 1, {limit})", self.item.real_field),
                    &format!("{}_truncated", self.item.field),
                )
            } else {
                let real = self.item.real_field.clone();
                query.add_field(&t, &real, "")
            };
            (base.clone(), base)
        } else if matches!(plugin.as_str(), "taxonomy_index_tid" | "many_to_one") {
            // ManyToOne::summaryQuery(): the table with its views data join,
            // the name of the term (`name table`, `name field`).
            let join = query.views_join(data, &self.item.table, &self.item.relationship)?;
            let t = query.ensure_table_join(&self.item.table, &self.item.relationship, join)?;
            self.item.table_alias = Some(t.clone());
            let real = self.item.real_field.clone();
            let base = query.add_field(&t, &real, "");
            let name = if plugin == "taxonomy_index_tid" {
                let join = crate::query::Join {
                    table: "taxonomy_term_field_data".into(),
                    field: "tid".into(),
                    left_table: t.clone(),
                    left_field: "tid".into(),
                    kind: crate::query::JoinType::Left,
                    extra: Vec::new(),
                    extra_or: false,
                    left_formula: None,
                    formula: None,
                };
                let alias = query.add_table(
                    "taxonomy_term_field_data",
                    &self.item.relationship,
                    join,
                    None,
                )?;
                query.add_field(&alias, "name", "")
            } else {
                base.clone()
            };
            (base, name)
        } else if matches!(
            plugin.as_str(),
            "numeric" | "node_nid" | "entity_target_id" | "file_fid"
        ) {
            // ArgumentPluginBase::summaryQuery(); `node_nid` has the
            // `name field` `title` on its own table.
            let t = self.item.ensure_my_table(query, data)?;
            let real = self.item.real_field.clone();
            let base = query.add_field(&t, &real, "");
            let name = if plugin == "node_nid" {
                query.add_field(&t, "title", "")
            } else {
                base.clone()
            };
            (base, name)
        } else {
            return Err(ViewsError::NotPorted(format!(
                "argument summary of plugin {plugin}"
            )));
        };
        // summaryBasics(): COUNT() of the base field and the group by.
        let (base_table, base_field) = (query.base_table.clone(), query.base_field.clone());
        let count_alias =
            query.add_field_fn(&base_table, &base_field, "num_records", Some("count"));
        query.add_group_by(&name_alias);
        Ok(SummaryAliases {
            base_alias,
            name_alias,
            count_alias,
        })
    }

    /// `summaryName($data)`: the name of a summary row (`labels`: the
    /// label of a referenced entity, `entity_target_id`).
    #[must_use]
    pub fn summary_name(
        &self,
        aliases: &SummaryAliases,
        row: &crate::executable::ResultRow,
        env: &FilterEnv,
        labels: &dyn Fn(&str) -> Option<String>,
    ) -> String {
        let value = row.value(&aliases.name_alias).unwrap_or("").to_owned();
        let plugin = self.item.plugin_id.as_str();
        // Date arguments: strtotime() of the value in UTC.
        let date = |y: i64, m: i8, d: i8, pattern: &str| -> Option<String> {
            if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
                return None;
            }
            let ts = days_from_civil(y, i64::from(m), i64::from(d)) * 86_400;
            let d = rupal_component::datetime::DateTimePlus::create_from_timestamp(
                ts,
                Some("UTC"),
                &rupal_component::datetime::Settings::default(),
            )
            .ok()?;
            rupal_string_translation::format_date(&d, pattern, None)
        };
        let num = |s: &str| s.parse::<i64>().unwrap_or(0);
        let part = |from: usize, len: usize| value.get(from..from + len).map_or(0, num);
        let named = match plugin {
            "node_type" => Some(env.bundles.iter().find(|(id, _)| *id == value).map_or_else(
                || rupal_string_translation::translate("Unknown content type", "").into_owned(),
                |(_, label)| label.clone(),
            )),
            "date_fulldate" => date(
                part(0, 4),
                i8::try_from(part(4, 2)).unwrap_or(0),
                i8::try_from(part(6, 2)).unwrap_or(0),
                "F j, Y",
            ),
            "date_year_month" => date(part(0, 4), i8::try_from(part(4, 2)).unwrap_or(0), 15, "F Y"),
            "date_month" => date(2005, i8::try_from(num(&value)).unwrap_or(0), 15, "F"),
            "date_day" => date(2005, 5, i8::try_from(num(&value)).unwrap_or(0), "j"),
            "date_week" => Some(rupal_form::php::to_str(&rupal_form::php::t(
                "Week @week",
                &[("@week", Value::str(&value))],
            ))),
            "entity_target_id" => {
                (!value.is_empty()).then(|| labels(&value).unwrap_or(value.clone()))
            }
            _ => None,
        };
        if let Some(n) = named {
            return n;
        }
        if value.is_empty() && plugin == "taxonomy_index_tid" {
            // `empty field name` of `taxonomy_index.tid`.
            return rupal_string_translation::translate("Uncategorized", "").into_owned();
        }
        value
    }

    /// `summaryArgument($data)`: the argument value of a summary row.
    #[must_use]
    pub fn summary_argument(
        &self,
        aliases: &SummaryAliases,
        row: &crate::executable::ResultRow,
    ) -> String {
        let value = row.value(&aliases.base_alias).unwrap_or("").to_owned();
        match self.item.plugin_id.as_str() {
            // ManyToOne::summaryArgument(): 0 for an empty value.
            "taxonomy_index_tid" | "many_to_one" if rupal_render::markup::php_empty_str(&value) => {
                "0".into()
            }
            // StringArgument::summaryArgument(): `transform_dash`.
            "string" | "node_type" if truthy(self.item.options.get("transform_dash")) => {
                value.replace(' ', "-")
            }
            _ => value,
        }
    }

    /// `query()` of the argument with the value `value`.
    ///
    /// # Errors
    ///
    /// No join to the table.
    pub fn query(
        &mut self,
        query: &mut SqlQuery,
        data: &ViewsData,
        value: &str,
        env: &FilterEnv,
    ) -> Result<(), ViewsError> {
        let plugin = self.item.plugin_id.clone();
        if plugin == "null" {
            return Ok(());
        }
        // Formula::query() with Date::getFormula(): the timestamp in the
        // argument's format equals the value.
        if let Some(format) = date_argument_format(&plugin) {
            let t = self.item.ensure_my_table(query, data)?;
            let field = crate::date_sql::mysql_date_field(
                &format!("{t}.{}", self.item.real_field),
                env.request.timezone_offset,
            );
            let formula = crate::date_sql::mysql_date_format(&field, format);
            let placeholder =
                query.placeholder(&format!("{}_{}", self.item.table, self.item.field));
            let mut args = Args::new();
            args.add(placeholder.clone(), value);
            query.add_where_expression(0, &format!("{formula} = {placeholder}"), args);
            query.mysql_only = true;
            return Ok(());
        }
        // ManyToOne::query() (TaxonomyIndexTid): the helper with `or` of
        // the value, or the operator and values of `breakString()`.
        if matches!(plugin.as_str(), "taxonomy_index_tid" | "many_to_one") {
            let (operator, values) = if truthy(self.item.options.get("break_phrase")) {
                let (op, values) = break_string_op(value);
                // `numeric` definitions: intval() of each value.
                let numeric = plugin == "taxonomy_index_tid";
                let values = values
                    .iter()
                    .map(|v| {
                        if numeric {
                            DbValue::Int(rupal_typed_data::php::to_int(&Value::str(v)))
                        } else {
                            DbValue::Str(v.clone())
                        }
                    })
                    .collect();
                let op = if op == "and" {
                    crate::many_to_one::Operator::And
                } else {
                    crate::many_to_one::Operator::Or
                };
                (op, values)
            } else {
                (
                    crate::many_to_one::Operator::Or,
                    vec![DbValue::Str(value.to_owned())],
                )
            };
            let helper = crate::many_to_one::ManyToOne {
                operator,
                values,
                // ManyToOneHelper::addFilter(): a join per value with
                // `reduce_duplicates` (the preview golden).
                reduce_duplicates: truthy(self.item.options.get("reduce_duplicates")),
                group: 0,
                has_group: false,
            };
            return helper.add_filter(&mut self.item, query, data);
        }
        let t = self.item.ensure_my_table(query, data)?;
        if matches!(plugin.as_str(), "string" | "node_type") {
            // StringArgument::query().
            let o = &self.item.options;
            let argument = if truthy(o.get("transform_dash")) {
                value.replace('-', " ")
            } else {
                value.to_owned()
            };
            let values = if truthy(o.get("break_phrase")) {
                break_string_op(&argument).1
            } else {
                vec![argument.clone()]
            };
            let column = format!("{t}.{}", self.item.real_field);
            if truthy(o.get("glossary")) {
                // getFormula(): the first `limit` characters.
                let limit = o.get("limit").map_or(0, rupal_typed_data::php::to_int);
                let field = format!("SUBSTRING({column}, 1, {limit})");
                let placeholder =
                    query.placeholder(&format!("{}_{}", self.item.table, self.item.field));
                let mut args = Args::new();
                let expression = if values.len() > 1 {
                    let names: Vec<String> = (0..values.len())
                        .map(|i| format!("{placeholder}__{i}"))
                        .collect();
                    for (n, v) in names.iter().zip(&values) {
                        args.add(n.clone(), v.as_str());
                    }
                    format!("{field} IN({})", names.join(", "))
                } else {
                    args.add(placeholder.clone(), argument.as_str());
                    format!("{field} = {placeholder}")
                };
                query.add_where_expression(0, &expression, args);
            } else if values.len() > 1 {
                query.add_where(
                    0,
                    &column,
                    CondValue::List(values.into_iter().map(DbValue::Str).collect()),
                    "IN",
                );
            } else {
                query.add_where(0, &column, CondValue::One(DbValue::Str(argument)), "=");
            }
            return Ok(());
        }
        let placeholder =
            query.placeholder(&format!("{}_{}", self.item.table, self.item.real_field));
        let not = truthy(self.item.options.get("not"));
        let field = &self.item.real_field;
        // `break_phrase`: HandlerBase::breakString() (`1+2` or `1,2`).
        let values = if truthy(self.item.options.get("break_phrase")) {
            break_string(value)
        } else {
            vec![value.to_owned()]
        };
        // `not`: the NULL check (`NumericArgument::query()`).
        let null_check = if not {
            format!(" OR {t}.{field} IS NULL")
        } else {
            String::new()
        };
        let mut args = Args::new();
        let expression = if values.len() > 1 {
            // `:name[]`, expanded like Connection::expandArguments().
            let operator = if not { "NOT IN" } else { "IN" };
            let names: Vec<String> = (0..values.len())
                .map(|i| format!("{placeholder}__{i}"))
                .collect();
            for (n, v) in names.iter().zip(&values) {
                args.add(n.clone(), v.as_str());
            }
            format!("{t}.{field} {operator}({}){null_check}", names.join(", "))
        } else {
            args.add(placeholder.clone(), value);
            let operator = if not { "!=" } else { "=" };
            format!("{t}.{field} {operator} {placeholder}{null_check}")
        };
        query.add_where_expression(0, &expression, args);
        Ok(())
    }
}

/// `HandlerBase::breakString($str)` with its operator: `or` for `1+2`
/// (`1 2`), `and` for `1,2` (and a single value), `""` when the string
/// matches neither form (no values).
#[must_use]
pub fn break_string_op(s: &str) -> (&'static str, Vec<String>) {
    let values = break_string(s);
    if values.is_empty() {
        return ("", values);
    }
    let word = |w: &str| {
        !w.is_empty()
            && w.chars()
                .all(|c| c.is_alphanumeric() || c == '_' || c == '-' || c == '.')
    };
    let or_form = s.contains(['+', ' '])
        && s.split(['+', ' ']).filter(|p| !p.is_empty()).all(word)
        && !s.starts_with(['+', ' '])
        && !s.ends_with(['+', ' ']);
    (if or_form { "or" } else { "and" }, values)
}

/// PHP's `is_numeric()`: optional leading white space, a sign, digits with
/// an optional fraction, an optional exponent, optional trailing white
/// space.
#[must_use]
pub fn php_is_numeric(s: &str) -> bool {
    let t = s.trim_start_matches([' ', '\t', '\n', '\r', '\x0b', '\x0c']);
    let t = t.trim_end_matches([' ', '\t', '\n', '\r', '\x0b', '\x0c']);
    let b = t.as_bytes();
    let mut i = 0;
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        i += 1;
    }
    let start = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    let int_digits = i - start;
    let mut frac_digits = 0;
    if i < b.len() && b[i] == b'.' {
        i += 1;
        let f = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        frac_digits = i - f;
    }
    if int_digits + frac_digits == 0 {
        return false;
    }
    if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
        let mut j = i + 1;
        if j < b.len() && (b[j] == b'+' || b[j] == b'-') {
            j += 1;
        }
        let e = j;
        while j < b.len() && b[j].is_ascii_digit() {
            j += 1;
        }
        if j == e {
            return false;
        }
        i = j;
    }
    i == b.len()
}

/// The words of `StringFilter::opContainsWord()`: `WORDS_PATTERN`
/// (`/ (-?)("[^"]+"|[^" ]+)/i` on `' ' . $value`), a quoted phrase is one
/// word; each word trimmed of `,?!();:-`, split on spaces, trimmed of
/// ` ,!?`.
#[must_use]
pub fn contains_words(value: &str) -> Vec<String> {
    let subject = format!(" {value}");
    let bytes = subject.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b' ' {
            i += 1;
            continue;
        }
        let mut j = i + 1;
        if j < bytes.len() && bytes[j] == b'-' {
            j += 1;
        }
        // `"[^"]+"`, else `[^" ]+`.
        let quoted_end = (j < bytes.len() && bytes[j] == b'"')
            .then(|| subject[j + 1..].find('"').map(|e| j + 1 + e))
            .flatten()
            .filter(|e| *e > j + 1);
        let (m, next) = if let Some(e) = quoted_end {
            (&subject[j..=e], e + 1)
        } else {
            let end = subject[j..]
                .find(['"', ' '])
                .map_or(subject.len(), |e| j + e);
            if end == j {
                i += 1;
                continue;
            }
            (&subject[j..end], end)
        };
        let phrase = m.starts_with('"');
        let inner = if phrase { &m[1..m.len() - 1] } else { m };
        let words = inner.trim_matches(|c| ",?!();:-".contains(c));
        let list: Vec<&str> = if phrase {
            vec![words]
        } else {
            words.split(' ').filter(|w| !w.is_empty()).collect()
        };
        for w in list {
            out.push(w.trim_matches(|c| " ,!?".contains(c)).to_owned());
        }
        i = next;
    }
    out
}

/// `HandlerBase::breakString($str, FALSE)`: the values of `1+2` (or) or
/// `1,2` (and); empty values are dropped. A string that matches neither
/// form gives no values.
pub fn break_string(s: &str) -> Vec<String> {
    let word = |w: &str| {
        !w.is_empty()
            && w.chars()
                .all(|c| c.is_alphanumeric() || c == '_' || c == '-' || c == '.')
    };
    let or_form = s.contains(['+', ' '])
        && s.split(['+', ' ']).filter(|p| !p.is_empty()).all(word)
        && !s.starts_with(['+', ' '])
        && !s.ends_with(['+', ' ']);
    let parts: Vec<&str> = if or_form {
        s.split(['+', ' ']).collect()
    } else if s.split([',', ' ']).filter(|p| !p.is_empty()).all(word)
        && !s.starts_with([',', ' '])
        && !s.ends_with([',', ' '])
    {
        s.split(',').collect()
    } else {
        Vec::new()
    };
    parts
        .into_iter()
        .filter(|p| !p.is_empty())
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::break_string;

    #[test]
    fn contains_words_like_php() {
        use super::contains_words;
        assert_eq!(contains_words("s3"), ["s3"]);
        assert_eq!(
            contains_words("spike \"s3 sp\" png"),
            ["spike", "s3 sp", "png"]
        );
        assert_eq!(contains_words("a, b!"), ["a", "b"]);
        assert_eq!(contains_words("-x"), ["x"]);
        assert!(contains_words("").is_empty());
    }

    #[test]
    fn break_string_like_php() {
        // `+` (or ` ` from a decoded `+`): or; `,`: and; `++` leaves no
        // empty value; explode(',') keeps the space of `1, 2`.
        assert_eq!(break_string("1+2"), ["1", "2"]);
        assert_eq!(break_string("1 2"), ["1", "2"]);
        assert_eq!(break_string("1++2"), ["1", "2"]);
        assert_eq!(break_string("1,2,3"), ["1", "2", "3"]);
        assert_eq!(break_string("1, 2"), ["1", " 2"]);
        assert_eq!(break_string("7"), ["7"]);
        assert_eq!(break_string("0"), ["0"]);
        // Neither form.
        assert!(break_string("1+").is_empty());
        assert!(break_string("a;b").is_empty());
        assert!(break_string("").is_empty());
    }
}
