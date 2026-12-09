//! `ViewExecutable`: builds the query of one display from the handlers, the
//! exposed input, the style's click sort and the pager, and executes it.

use rupal_database::{Connection, Driver, Select};
use rupal_php_compat::{PhpArray, Value};

use crate::ViewsError;
use crate::config::ViewConfig;
use crate::data::ViewsData;
use crate::handlers::{
    Area, Argument, ExposedError, Field, Filter, FilterEnv, HandlerItem, Relationship, Sort,
};
use crate::pager::Pager;
use crate::query::{EntityTable, SqlQuery};

/// An option as text.
fn text(a: &PhpArray, key: &str) -> String {
    a.get(key)
        .and_then(rupal_typed_data::php::to_string)
        .unwrap_or_default()
}

/// A nested options array (empty when missing).
fn sub(a: &PhpArray, key: &str) -> PhpArray {
    match a.get(key) {
        Some(Value::Array(x)) => x.clone(),
        _ => PhpArray::new(),
    }
}

/// The request and site facts a view runs with.
#[derive(Debug, Clone, Default)]
pub struct ViewContext {
    /// `$request->query->all()` (scalar values).
    pub query: Vec<(String, String)>,
    /// Filter facts (bundles, multilingual, node grants, substitutions).
    pub env: FilterEnv,
    /// `setItemsPerPage()` before the build (tests, blocks).
    pub items_per_page: Option<u64>,
    /// `setArguments()`: the contextual filter values (route `arg_N`).
    pub args: Vec<String>,
}

impl ViewContext {
    /// The substitutions of `views_query_substitutions` for an account:
    /// views (`***CURRENT_LANGUAGE***`, ...), user (`***CURRENT_USER***`)
    /// and node (`***BYPASS_NODE_ACCESS***`, ...).
    #[must_use]
    pub fn substitutions(uid: u64, has_permission: &dyn Fn(&str) -> bool) -> Vec<(String, String)> {
        let flag = |p: &str| if has_permission(p) { "1" } else { "0" }.to_owned();
        vec![
            ("***CURRENT_USER***".into(), uid.to_string()),
            ("***ADMINISTER_NODES***".into(), flag("administer nodes")),
            (
                "***VIEW_OWN_UNPUBLISHED_NODES***".into(),
                flag("view own unpublished content"),
            ),
            (
                "***BYPASS_NODE_ACCESS***".into(),
                flag("bypass node access"),
            ),
            // MediaHooks::viewsQuerySubstitutions().
            ("***ADMINISTER_MEDIA***".into(), flag("administer media")),
            (
                "***VIEW_OWN_UNPUBLISHED_MEDIA***".into(),
                flag("view own unpublished media"),
            ),
            ("***CURRENT_LANGUAGE***".into(), "en".into()),
            ("***DEFAULT_LANGUAGE***".into(), "en".into()),
            ("***LANGUAGE_language_content***".into(), "en".into()),
            ("***LANGUAGE_language_interface***".into(), "en".into()),
        ]
    }

    fn get(&self, key: &str) -> Option<&str> {
        self.query
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }
}

/// One result row (`ResultRow`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResultRow {
    /// The columns of the row (alias, PHP string value; `None` for NULL):
    /// what the field plugins with a column read (`getValue()`).
    pub values: Vec<(String, Option<String>)>,
    /// `index`.
    pub index: usize,
    /// The base entity ID (`$row->nid`).
    pub id: i64,
    /// The IDs of the relationship entities (relationship ID, entity ID).
    pub relationship_ids: Vec<(String, i64)>,
    /// The row's language (`TranslationLanguageRenderer`: the `langcode`
    /// field of entity rows on multilingual sites), when queried.
    pub langcode: Option<String>,
}

/// The result of `execute()`.
#[derive(Debug, Clone, Default)]
pub struct ViewResult {
    /// `$view->result`.
    pub rows: Vec<ResultRow>,
    /// `$view->total_rows`.
    pub total_rows: Option<u64>,
    /// `getCurrentPage()` after `updatePageInfo()`.
    pub current_page: Option<u64>,
}

/// The table style's sort state (`$this->active`, `$this->order`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TableSort {
    /// The active column (field ID).
    pub active: Option<String>,
    /// `asc` or `desc`.
    pub order: String,
}

/// One view on one display.
#[derive(Debug, Clone)]
pub struct ViewExecutable {
    /// The view config.
    pub config: ViewConfig,
    /// The display ID.
    pub display_id: String,
    /// The fields (`$view->field`), in config order, without the ones
    /// whose `access()` fails.
    pub fields: Vec<Field>,
    /// The filters.
    pub filters: Vec<Filter>,
    /// The sorts.
    pub sorts: Vec<Sort>,
    /// The relationships.
    pub relationships: Vec<Relationship>,
    /// The `empty` area handlers.
    pub empty: Vec<Area>,
    /// The `header` area handlers.
    pub header: Vec<Area>,
    /// The `footer` area handlers.
    pub footer: Vec<Area>,
    /// The arguments (contextual filters).
    pub arguments: Vec<Argument>,
    /// `build_info['fail']`: an argument failed (missing or not valid) and
    /// its action is "not found".
    pub failed: bool,
    /// `build_info['denied']`: an argument's action is "access denied".
    pub denied: bool,
    /// `defaultEmpty()` of an argument or `InputRequired::query()` without
    /// input: the view is built and executed without a query (the empty
    /// text).
    pub empty_result: bool,
    /// The exposed form plugin (`basic`, `input_required`).
    pub exposed_form: String,
    /// `exposed_form.options.expose_sort_order` (default TRUE): the exposed
    /// form has a `sort_order` select.
    pub expose_sort_order: bool,
    /// The pager.
    pub pager: Pager,
    /// The query plugin.
    pub query: SqlQuery,
    /// `build_info['abort']`: exposed form errors.
    pub errors: Vec<ExposedError>,
    /// The table style's sort.
    pub table_sort: TableSort,
    /// The style plugin ID.
    pub style: String,
    /// The style options.
    pub style_options: PhpArray,
    /// The context.
    pub ctx: ViewContext,
    /// `exposed_raw_input`: the input of the exposed filters that the
    /// build accepted, in filter order.
    pub exposed_raw_input: Vec<(String, String)>,
    /// The request is an AJAX request (`Html::setIsAjax()`: the random
    /// suffixes of `Html::getUniqueId()` in the table header IDs).
    pub is_ajax: bool,
    /// `build_info['query']` after the execution: the SQL and arguments of
    /// the main query (the Views UI preview prints it).
    pub last_query: Option<(String, rupal_database::Args)>,
    /// `build_info['summary']`: the argument whose default action
    /// `summary` built the query (its index and aliases).
    pub summary: Option<(usize, crate::handlers::SummaryAliases)>,
    /// workspaces' `ViewsOperations::viewsQueryAlter()` input in an active
    /// workspace (set by `execute()` before the build).
    pub workspace_alter: Option<crate::workspaces::WorkspaceViewsAlter>,
    built: bool,
}

fn items(display: &crate::config::DisplayConfig<'_>, key: &str) -> Vec<(String, PhpArray)> {
    display
        .option_array(key)
        .iter()
        .filter_map(|(k, v)| match v {
            Value::Array(a) => Some((
                String::from_utf8_lossy(&k.to_php_string()).into_owned(),
                a.clone(),
            )),
            _ => None,
        })
        .collect()
}

impl ViewExecutable {
    /// `ViewExecutable` with `setDisplay()` and `initHandlers()`: creates the
    /// handlers and drops those whose `access()` fails.
    ///
    /// # Errors
    ///
    /// An unknown display or an unported handler or plugin.
    pub fn new(
        config: ViewConfig,
        display_id: &str,
        data: &ViewsData,
        ctx: ViewContext,
    ) -> Result<Self, ViewsError> {
        let display = config
            .display(display_id)
            .ok_or_else(|| ViewsError::Config(format!("no display {display_id}")))?;
        let item = |id: &str, o: &PhpArray| HandlerItem::from_options(id, o, data);
        let mut fields = Vec::new();
        let table_style =
            rupal_form::php::str_of(&display.option_array("style"), "type") == "table";
        for (id, o) in items(&display, "fields") {
            let mut f = Field::new(item(&id, &o))?;
            f.fill_defaults(table_style);
            if f.access(&ctx.env) {
                fields.push(f);
            }
        }
        let mut filters = Vec::new();
        for (id, o) in items(&display, "filters") {
            let f = Filter::new(item(&id, &o), data)?;
            if f.access(&ctx.env) {
                filters.push(f);
            }
        }
        let sorts = items(&display, "sorts")
            .iter()
            .map(|(id, o)| Sort::new(item(id, o)))
            .collect::<Result<Vec<_>, _>>()?;
        let relationships = items(&display, "relationships")
            .iter()
            .map(|(id, o)| Relationship::new(item(id, o), data))
            .collect::<Result<Vec<_>, _>>()?;
        let empty = items(&display, "empty")
            .iter()
            .map(|(id, o)| Area::new(item(id, o)))
            .collect::<Result<Vec<_>, _>>()?;
        let arguments = items(&display, "arguments")
            .iter()
            .map(|(id, o)| Argument::new(item(id, o)))
            .collect::<Result<Vec<_>, _>>()?;
        let header = items(&display, "header")
            .iter()
            .map(|(id, o)| Area::new(item(id, o)))
            .collect::<Result<Vec<_>, _>>()?;
        let footer = items(&display, "footer")
            .iter()
            .map(|(id, o)| Area::new(item(id, o)))
            .collect::<Result<Vec<_>, _>>()?;
        let mut pager = Pager::from_option(&display.option_array("pager"))?;
        if let Some(n) = ctx.items_per_page {
            pager.items_per_page = n;
        }
        let style_option = display.option_array("style");
        let style = style_option
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or("default")
            .to_owned();
        if !matches!(
            style.as_str(),
            "default" | "table" | "rss" | "grid_responsive" | "html_list" | "grid" | "serializer"
        ) {
            return Err(ViewsError::NotPorted(format!("style plugin {style}")));
        }
        let style_options = match style_option.get("options") {
            Some(Value::Array(o)) => o.clone(),
            _ => PhpArray::new(),
        };
        let query_type = display
            .option_array("query")
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or("views_query")
            .to_owned();
        if query_type != "views_query" {
            return Err(ViewsError::NotPorted(format!("query plugin {query_type}")));
        }
        let query = SqlQuery::new(&config.base_table, &config.base_field);
        let exposed_form = display
            .option_array("exposed_form")
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or("basic")
            .to_owned();
        let expose_sort_order = display
            .option_array("exposed_form")
            .get("options")
            .and_then(Value::as_array)
            .and_then(|o| o.get("expose_sort_order"))
            .is_none_or(rupal_typed_data::php::to_bool);
        if !matches!(exposed_form.as_str(), "basic" | "input_required") {
            return Err(ViewsError::NotPorted(format!(
                "exposed form plugin {exposed_form}"
            )));
        }
        Ok(Self {
            display_id: display_id.to_owned(),
            fields,
            filters,
            sorts,
            relationships,
            empty,
            header,
            footer,
            arguments,
            failed: false,
            denied: false,
            empty_result: false,
            exposed_form,
            expose_sort_order,
            pager,
            query,
            errors: Vec::new(),
            table_sort: TableSort::default(),
            style,
            style_options,
            ctx,
            exposed_raw_input: Vec::new(),
            is_ajax: false,
            last_query: None,
            summary: None,
            workspace_alter: None,
            built: false,
            config,
        })
    }

    /// `build()`: relationships, filter groups, exposed input and filters,
    /// fields, sorts (or the table click sort), the pager and the entity
    /// tables. After exposed form errors ([`Self::errors`]) nothing more is
    /// built (`build_info['abort']`).
    ///
    /// # Errors
    ///
    /// An unported operator or a missing join.
    pub fn build(&mut self, data: &ViewsData) -> Result<(), ViewsError> {
        if self.built {
            return Ok(());
        }
        self.built = true;
        let display = self
            .config
            .display(&self.display_id)
            .ok_or_else(|| ViewsError::Config("display vanished".into()))?;

        // The exposed form: validation of the input of each exposed filter.
        let input = self.ctx.query.clone();
        let mut accepted = Vec::with_capacity(self.filters.len());
        for f in &mut self.filters {
            match f.accept_exposed_input(&input, &self.ctx.env) {
                Ok(a) => {
                    // ViewsExposedForm::submitForm(): the form values minus
                    // the keys of the handlers that did not accept the
                    // input. The excluded keys are handler IDs, so a value
                    // whose identifier differs from its filter's ID stays
                    // (`user` of the `combine` filter, `role` of
                    // `roles_target_id`), with the form's default.
                    if f.is_exposed() {
                        let id = f.identifier();
                        let value = input.iter().find(|(k, _)| *k == id).map(|(_, v)| v.clone());
                        if a {
                            if let Some(v) = value {
                                self.exposed_raw_input.push((id, v));
                            }
                        } else if id != f.item.id || required_group(f) {
                            let textfield = !f.is_grouped()
                                && matches!(
                                    f.plugin,
                                    crate::handlers::FilterPlugin::String
                                        | crate::handlers::FilterPlugin::Combine
                                );
                            let default = if textfield { "" } else { "All" };
                            self.exposed_raw_input
                                .push((id, value.unwrap_or_else(|| default.to_owned())));
                        }
                    }
                    accepted.push(a);
                }
                Err(e) => {
                    self.errors.push(e);
                    accepted.push(false);
                }
            }
        }
        // workspaces' FormOperations::formAlter() adds the hidden
        // `active_workspace_id` value to the exposed form in a workspace;
        // submitForm() keeps it with the other form values.
        if self.filters.iter().any(|f| f.is_exposed())
            && let Some(ws) = rupal_entity::workspaces::active_id()
        {
            self.exposed_raw_input
                .push(("active_workspace_id".to_owned(), ws));
        }
        if !self.errors.is_empty() {
            return Ok(());
        }
        // InputRequired::query(): no exposed input, no query.
        if self.exposed_form == "input_required"
            && !self
                .filters
                .iter()
                .any(|f| f.is_exposed() && self.ctx.query.iter().any(|(k, _)| *k == f.identifier()))
        {
            self.empty_result = true;
            return Ok(());
        }

        for r in &mut self.relationships {
            r.query(&mut self.query, data)?;
        }
        if !self.filters.is_empty() {
            let groups = display.option_array("filter_groups");
            let operator = groups
                .get("operator")
                .and_then(Value::as_str)
                .unwrap_or("AND")
                .to_owned();
            self.query.set_group_operator(&operator);
            let list = match groups.get("groups") {
                Some(Value::Array(g)) => g.clone(),
                _ => {
                    let mut g = PhpArray::new();
                    g.insert(1, Value::str("AND"));
                    g
                }
            };
            for (k, v) in list.iter() {
                let id = match k {
                    rupal_php_compat::ArrayKey::Int(i) => *i,
                    rupal_php_compat::ArrayKey::Str(s) => {
                        String::from_utf8_lossy(s).parse().unwrap_or(0)
                    }
                };
                let conj = rupal_typed_data::php::to_string(v).unwrap_or_else(|| "AND".into());
                self.query.set_where_group(&conj, id);
            }
        }
        for (f, accept) in self.filters.iter_mut().zip(accepted) {
            if accept {
                if f.plugin == crate::handlers::FilterPlugin::Combine {
                    // Combine::query(): `$this->view->field[$id]` of each
                    // ID in `fields` that the view has.
                    let ids: Vec<String> = match f.item.options.get("fields") {
                        Some(rupal_php_compat::Value::Array(a)) => a
                            .iter()
                            .filter_map(|(_, v)| rupal_typed_data::php::to_string(v))
                            .collect(),
                        _ => Vec::new(),
                    };
                    f.combine_fields = ids
                        .iter()
                        .filter_map(|id| self.fields.iter().find(|h| &h.item.id == id))
                        .map(|h| h.item.clone())
                        .collect();
                }
                f.query(&mut self.query, data, &self.ctx.env)?;
            }
        }

        // _buildArguments(): a missing argument takes its default argument
        // or its default action; an argument that does not validate takes
        // its fail action; the exception value (`all`) adds no query.
        let mut args = self.ctx.args.clone();
        for i in 0..self.arguments.len() {
            let a = &self.arguments[i];
            let action = a.item.text("default_action");
            let mut value = args.get(i).cloned();
            if value.is_none() && action == "default" {
                value = crate::arguments::default_argument(a, &self.ctx)?;
                if let Some(v) = &value {
                    args.truncate(i);
                    args.push(v.clone());
                }
            } else if value.is_none() && action == "summary" {
                // defaultSummary(): the summary style of the argument, its
                // query instead of the fields, its sort instead of the
                // sorts.
                let a = &self.arguments[i];
                let summary = sub(&a.item.options, "summary");
                let format = match text(&summary, "format") {
                    f if f.is_empty() => "default_summary".to_owned(),
                    f => f,
                };
                if !matches!(format.as_str(), "default_summary" | "unformatted_summary") {
                    return Err(ViewsError::NotPorted(format!("summary style {format}")));
                }
                let summary_options = sub(&a.item.options, "summary_options");
                let order = match text(&summary, "sort_order") {
                    o if o.is_empty() => "asc".to_owned(),
                    o => o,
                };
                let by_count = summary
                    .get("number_of_records")
                    .is_some_and(rupal_typed_data::php::to_bool);
                self.query.clear_fields();
                let env = self.ctx.env.clone();
                let aliases = self.arguments[i].summary_query(&mut self.query, data, &env)?;
                let by = if by_count {
                    aliases.count_alias.clone()
                } else {
                    aliases.name_alias.clone()
                };
                self.query.add_order_by(None, None, &order, &by);
                // DefaultSummary::query(): `override` sets the items per page.
                if summary_options
                    .get("override")
                    .is_some_and(rupal_typed_data::php::to_bool)
                {
                    let n = summary_options
                        .get("items_per_page")
                        .map_or(0, rupal_typed_data::php::to_int);
                    self.pager.items_per_page = u64::try_from(n).unwrap_or(0);
                }
                self.style = format;
                self.style_options = summary_options;
                self.summary = Some((i, aliases));
                break;
            } else if value.is_none() {
                match action.as_str() {
                    "" | "ignore" => {}
                    other => argument_action(
                        other,
                        &mut self.failed,
                        &mut self.denied,
                        &mut self.empty_result,
                    )?,
                }
                break;
            }
            let exception = value.as_deref().is_some_and(|v| a.is_exception(v));
            if !exception && crate::arguments::validate(a, value.as_deref())? == Some(false) {
                let fail = a.fail_action();
                argument_action(
                    &fail,
                    &mut self.failed,
                    &mut self.denied,
                    &mut self.empty_result,
                )?;
                break;
            }
            if let (Some(v), false) = (value, exception) {
                let env = self.ctx.env.clone();
                self.arguments[i].query(&mut self.query, data, &v, &env)?;
            }
        }
        self.ctx.args = args;
        if self.failed || self.denied || self.empty_result {
            return Ok(());
        }

        // _build('field') (the style uses fields): the columns of the field
        // plugins, with aggregation when the display groups.
        let use_groupby = display
            .option("group_by")
            .is_some_and(rupal_typed_data::php::to_bool);
        self.query.group_by = use_groupby;
        // The summary styles use no fields and build no sorts.
        let summary = self.summary.is_some();
        if !summary {
            for f in &mut self.fields {
                f.query(&mut self.query, data, use_groupby)?;
            }
        }

        // Sorts: the table style decides (buildSort()/buildSortPost()).
        let build_sorts = if summary {
            false
        } else if self.style == "table" {
            self.table_build_sort()
        } else {
            true
        };
        if build_sorts {
            // ExposedFormPluginBase::query(): with exposed sorts only the
            // chosen one (`sort_by`, default the first) and the others
            // that are not exposed.
            let sort_by = self.sort_by();
            let sort_order = self.sort_order();
            for s in &mut self.sorts {
                if let Some(by) = &sort_by
                    && s.is_exposed()
                {
                    if s.field_identifier() != *by {
                        continue;
                    }
                    // The submitted (or default) `sort_order` of the
                    // exposed form.
                    if let Some(order) = &sort_order {
                        s.item.options.insert("order", Value::str(order));
                    }
                }
                s.query(&mut self.query, data, &self.ctx.env)?;
            }
        }
        if self.style == "table" {
            self.table_build_sort_post(data)?;
        }

        // The pager (`SqlBase::query()`).
        self.pager.set_current_page_from_query(self.ctx.get("page"));
        let (limit, offset) = self.pager.limit_offset();
        self.query.limit = limit;
        self.query.offset = offset;

        // Sql::query(): entity tables and tags.
        let mut entity_tables = Vec::new();
        if let Some(t) = data.table(&self.config.base_table)
            && let Some(et) = &t.entity_type
        {
            // getEntityTableInfo(): a revision base table selects the
            // revision key (`vid`).
            let id_field = if t.entity_revision {
                entity_revision_key(et)
            } else {
                entity_id_key(et)
            };
            entity_tables.push(EntityTable {
                alias: self.config.base_table.clone(),
                entity_type: et.clone(),
                id_field: id_field.to_owned(),
                relationship: "none".into(),
            });
        }
        for r in &self.relationships {
            if let (Some(alias), Some(et)) = (
                &r.alias,
                data.table(&r.base).and_then(|t| t.entity_type.clone()),
            ) {
                entity_tables.push(EntityTable {
                    alias: alias.clone(),
                    id_field: entity_id_key(&et).to_owned(),
                    entity_type: et,
                    relationship: r.item.id.clone(),
                });
            }
        }
        // A base table without an entity type (`watchdog`): the base field
        // is the row ID (`Sql::query()` adds it as the first field).
        if !entity_tables.iter().any(|t| t.relationship == "none") {
            let (base, field) = (
                self.config.base_table.clone(),
                self.config.base_field.clone(),
            );
            self.query.add_field(&base, &field, "");
        }
        self.query.entity_tables = entity_tables;
        // EntityRow::query(): `TranslationLanguageRenderer::query()` (the
        // display option `rendering_language`, default
        // `***LANGUAGE_entity_translation***`) on multilingual sites adds the
        // langcode of the base data table.
        if self.row_langcode_field().is_some() {
            let base = self.config.base_table.clone();
            self.query.add_field(&base, "langcode", "");
        }
        self.query.add_tag("views");
        self.query.add_tag(&format!("views_{}", self.config.id));
        if let Some(tag) = data
            .table(&self.config.base_table)
            .and_then(|t| t.base.as_ref())
            .and_then(|b| b.access_query_tag.clone())
        {
            self.query.add_tag(&tag);
        }
        // `$this->query->alter($this)`: hook_views_query_alter() of
        // workspaces, before `Sql::build()` adds the entity IDs.
        if let Some(input) = &self.workspace_alter {
            crate::workspaces::alter(&mut self.query, data, input);
        }
        Ok(())
    }

    /// The exposed sorts: field identifier and label (`exposedFormAlter()`).
    #[must_use]
    pub fn exposed_sorts(&self) -> Vec<(String, String)> {
        self.sorts
            .iter()
            .filter(|s| s.is_exposed())
            .map(|s| {
                let label = match s.item.options.get("expose") {
                    Some(Value::Array(e)) => e
                        .get("label")
                        .and_then(rupal_typed_data::php::to_string)
                        .unwrap_or_default(),
                    _ => String::new(),
                };
                (s.field_identifier(), label)
            })
            .collect()
    }

    /// The `sort_by` input of the exposed form: the request value when it
    /// names an exposed sort, else the first exposed sort; `None` without
    /// exposed sorts.
    #[must_use]
    pub fn sort_by(&self) -> Option<String> {
        let sorts = self.exposed_sorts();
        let first = sorts.first()?.0.clone();
        Some(match self.ctx.get("sort_by") {
            Some(v) if sorts.iter().any(|(id, _)| id == v) => v.to_owned(),
            _ => first,
        })
    }

    /// The `sort_order` value of the exposed form (`exposedFormAlter()`,
    /// `ExposedFormPluginBase::query()`): the request's `ASC`/`DESC`, else the
    /// default order (the chosen exposed sort's when `sort_by` names one,
    /// else the first sort's); `None` without the `sort_order` select.
    #[must_use]
    pub fn sort_order(&self) -> Option<String> {
        if !self.expose_sort_order || self.exposed_sorts().is_empty() {
            return None;
        }
        if let Some(v) = self.ctx.get("sort_order")
            && matches!(v, "ASC" | "DESC")
        {
            return Some(v.to_owned());
        }
        Some(self.default_sort_order())
    }

    /// `$default_sort_order` of `exposedFormAlter()`.
    #[must_use]
    pub fn default_sort_order(&self) -> String {
        let chosen = self.ctx.get("sort_by").and_then(|by| {
            self.sorts
                .iter()
                .find(|s| s.is_exposed() && s.field_identifier() == by)
        });
        chosen
            .or_else(|| self.sorts.first())
            .map(|s| s.item.text("order"))
            .unwrap_or_default()
    }

    /// The alias of the row language field ([`ResultRow::langcode`]): entity
    /// rows of a data table (`*_field_data`) on a multilingual site that
    /// render in the row's translation.
    fn row_langcode_field(&self) -> Option<String> {
        if !self.ctx.env.multilingual || !self.config.base_table.ends_with("_field_data") {
            return None;
        }
        let display = self.config.display(&self.display_id)?;
        let row = display.option_array("row");
        let entity_row = row
            .get("type")
            .and_then(rupal_typed_data::php::to_string)
            // DataEntityRow uses EntityTranslationRenderTrait like EntityRow.
            .is_some_and(|t| t.starts_with("entity:") || t == "data_entity")
            // EntityFieldRenderer::query() of the `field` plugins of media
            // rows (the `media` view lists each translation).
            || (self.config.base_table == "media_field_data"
                && self.fields.iter().any(|f| {
                    f.plugin == crate::handlers::FieldPlugin::EntityField
                        && f.item.relationship == "none"
                }));
        let rendering = display
            .option("rendering_language")
            .and_then(rupal_typed_data::php::to_string);
        let translation = rendering
            .as_deref()
            .is_none_or(|r| r == "***LANGUAGE_entity_translation***");
        (entity_row && translation).then(|| format!("{}_langcode", self.config.base_table))
    }

    /// `Table::buildSort()`: whether the view's own sorts are built.
    fn table_build_sort(&self) -> bool {
        let default = self
            .style_options
            .get("default")
            .and_then(rupal_typed_data::php::to_string)
            .unwrap_or_default();
        let has_field = |id: &str| self.fields.iter().any(|f| f.item.id == id);
        match self.ctx.get("order") {
            None if default == "-1" || !has_field(&default) => true,
            Some(order) if !has_field(order) => true,
            _ => !self
                .style_options
                .get("override")
                .is_some_and(rupal_typed_data::php::to_bool),
        }
    }

    /// `Table::buildSortPost()`: the click sort of the active column.
    fn table_build_sort_post(&mut self, data: &ViewsData) -> Result<(), ViewsError> {
        let info = match self.style_options.get("info") {
            Some(Value::Array(i)) => i.clone(),
            _ => PhpArray::new(),
        };
        let (sort, order) = match self.ctx.get("order") {
            None => {
                let default = self
                    .style_options
                    .get("default")
                    .and_then(rupal_typed_data::php::to_string)
                    .unwrap_or_default();
                if default.is_empty() || default == "-1" {
                    return Ok(());
                }
                let column_order = match info.get(default.as_str()) {
                    Some(Value::Array(c)) => c
                        .get("default_sort_order")
                        .and_then(rupal_typed_data::php::to_string)
                        .unwrap_or_default(),
                    _ => String::new(),
                };
                let order = if column_order.is_empty() {
                    match self
                        .style_options
                        .get("order")
                        .and_then(rupal_typed_data::php::to_string)
                    {
                        Some(o) if !o.is_empty() => o,
                        _ => "asc".to_owned(),
                    }
                } else {
                    column_order
                };
                (default, order)
            }
            Some(order) => {
                let sort = self.ctx.get("sort").unwrap_or("");
                let o = if sort.is_empty() {
                    "asc".to_owned()
                } else {
                    sort.to_lowercase()
                };
                (order.to_owned(), o)
            }
        };
        let Some(field) = self.fields.iter_mut().find(|f| f.item.id == sort) else {
            return Ok(());
        };
        let order = if order == "asc" || order == "desc" {
            order
        } else {
            "asc".to_owned()
        };
        field.click_sort(&mut self.query, data, &order)?;
        self.table_sort = TableSort {
            active: Some(sort),
            order,
        };
        Ok(())
    }

    /// The select of the built view without the range and the access
    /// alter (the count query of PHP).
    ///
    /// # Errors
    ///
    /// See [`SqlQuery::build`].
    pub fn count_select(&mut self, driver: Driver) -> Result<Select, ViewsError> {
        self.query.clone().build(driver)
    }

    /// The select that `execute()` runs: the access alter (`exists`, for
    /// `node_access` queries of accounts without bypass, when grant modules
    /// exist) and the range.
    ///
    /// # Errors
    ///
    /// See [`SqlQuery::build`].
    pub fn final_select(
        &mut self,
        driver: Driver,
        access: Option<Select>,
    ) -> Result<Select, ViewsError> {
        let mut select = self.query.clone().build(driver)?;
        if let Some(sub) = access {
            select.exists(sub);
        }
        let (limit, offset) = (self.query.limit, self.query.offset);
        if limit > 0 || offset > 0 {
            select.range(offset, if limit > 0 { limit } else { 999_999 });
        }
        Ok(select)
    }

    /// `execute()`: the count query (full pager), the query with the range,
    /// the result rows and the page info.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn execute(
        &mut self,
        conn: &Connection,
        data: &ViewsData,
        access: Option<(
            &rupal_entity::access::EntityAccessContext<'_>,
            &rupal_access::Account,
        )>,
    ) -> Result<ViewResult, ViewsError> {
        if !self.built {
            self.validate_arguments(conn).await?;
        }
        if self.failed {
            return Ok(ViewResult::default());
        }
        // workspaces' ViewsOperations::viewsQueryAlter(): the table mappings of the view's entity types.
        if !self.built && self.workspace_alter.is_none() {
            let tables: Vec<&str> = std::iter::once(self.config.base_table.as_str())
                .chain(self.relationships.iter().map(|r| r.base.as_str()))
                .collect();
            self.workspace_alter =
                crate::workspaces::prepare(conn, data, &tables, self.ctx.env.multilingual).await?;
            // The row loaders of the views of the other supported types
            // (`block_content`, `taxonomy_term`, `media`) read the data
            // tables: their views keep the 501 while the workspace tracks
            // entities of the type.
            if let Some(t) = data
                .table(&self.config.base_table)
                .and_then(|t| t.entity_type.clone())
                && t != "node"
            {
                rupal_entity::workspaces::guard_tracked(conn, &t, "A view")
                    .await
                    .map_err(|e| ViewsError::NotPorted(e.to_string()))?;
            }
        }
        self.build(data)?;
        if !self.errors.is_empty() || self.failed || self.denied || self.empty_result {
            return Ok(ViewResult::default());
        }
        let mut exists = None;
        if self.query.has_tag("node_access")
            && let Some((actx, account)) = access
        {
            exists = rupal_entity::access::node_access_query_condition(
                actx,
                "view",
                account,
                &self.config.base_table,
                None,
            )
            .await
            .map_err(|e| ViewsError::NotPorted(e.to_string()))?;
        }
        let select = self.final_select(conn.driver(), exists.clone())?;
        self.last_query = select.to_sql().ok();
        if self.pager.use_count_query() {
            let mut count = self.query.clone().build(conn.driver())?;
            if let Some(sub) = exists {
                count.exists(sub);
            }
            let rows = conn.execute_select(&count.count_query()).await?;
            let n = rows
                .first()
                .and_then(|r| r.columns().first().and_then(|(_, v)| v.as_i64()))
                .unwrap_or(0);
            let n = u64::try_from(n)
                .unwrap_or(0)
                .saturating_sub(self.pager.offset);
            self.pager.total_items = n;
            self.pager.update_page_info();
        }
        let rows = conn.execute_select(&select).await?;
        let langcode_alias = self.row_langcode_field();
        let mut result = ViewResult::default();
        for (index, row) in rows.iter().enumerate() {
            let get = |alias: &str| {
                row.columns()
                    .iter()
                    .find(|(k, _)| k == alias)
                    .and_then(|(_, v)| v.as_i64())
            };
            let mut ids = Vec::new();
            for t in &self.query.entity_tables {
                let alias = if t.relationship == "none" && t.id_field == self.config.base_field {
                    self.config.base_field.clone()
                } else {
                    format!("{}_{}", t.alias, t.id_field)
                };
                if let Some(id) = get(&alias) {
                    ids.push((t.relationship.clone(), id));
                }
            }
            let id = ids
                .iter()
                .find(|(r, _)| r == "none")
                .map(|(_, id)| *id)
                .or_else(|| get(&self.config.base_field))
                .unwrap_or(0);
            let langcode = langcode_alias.as_deref().and_then(|alias| {
                row.columns()
                    .iter()
                    .find(|(k, _)| k == alias)
                    .and_then(|(_, v)| v.to_php_string())
            });
            result.rows.push(ResultRow {
                values: row
                    .columns()
                    .iter()
                    .map(|(k, v)| (k.clone(), v.to_php_string()))
                    .collect(),
                index,
                id,
                relationship_ids: ids.into_iter().filter(|(r, _)| r != "none").collect(),
                langcode,
            });
        }
        match self.pager.kind {
            crate::pager::PagerKind::Mini => {
                // Mini::postExecute(): one row more means a next page.
                let ipp = self.pager.items_per_page;
                let current = self.pager.current_page;
                if ipp > 0 && result.rows.len() as u64 > ipp {
                    result.rows.pop();
                    self.pager.total_items = current * ipp + ipp + 1;
                } else {
                    self.pager.total_items = current * ipp + result.rows.len() as u64;
                }
                // Sql::execute(): postExecute() then updatePageInfo() (a
                // page past the end is clamped to the last page).
                self.pager.update_page_info();
            }
            crate::pager::PagerKind::Full => {}
            _ => self.pager.total_items = result.rows.len() as u64,
        }
        result.total_rows = Some(self.pager.total_items);
        result.current_page = self.pager.use_pager().then_some(self.pager.current_page);
        Ok(result)
    }
}

/// A grouped exposed filter with `expose.required` (the `status` filter of
/// the `media` view): `FilterPluginBase::acceptExposedInput()` skips
/// the `All` check of non-required input, so `ViewsExposedForm::
/// submitForm()` keeps its key in the raw input (`status=All` in the table
/// sort links), while `convertExposedInput()` adds no condition.
fn required_group(f: &crate::handlers::Filter) -> bool {
    f.is_grouped()
        && match f.item.options.get("expose") {
            Some(Value::Array(e)) => e
                .get("required")
                .is_some_and(rupal_typed_data::php::to_bool),
            _ => false,
        }
}

/// `getKey('id')` of the entity types views data names.
fn entity_id_key(entity_type: &str) -> &'static str {
    match entity_type {
        "user" => "uid",
        "taxonomy_term" => "tid",
        "file" => "fid",
        "comment" => "cid",
        "block_content" => "id",
        "media" => "mid",
        _ => "nid",
    }
}

/// `getKey('revision')` of a revisionable entity type.
fn entity_revision_key(entity_type: &str) -> &'static str {
    match entity_type {
        "node" => "vid",
        _ => "revision_id",
    }
}

impl ResultRow {
    /// `$row->{$alias}`.
    #[must_use]
    pub fn value(&self, alias: &str) -> Option<&str> {
        self.values
            .iter()
            .find(|(k, _)| k == alias)
            .and_then(|(_, v)| v.as_deref())
    }
}

impl ViewExecutable {
    /// `buildThemeFunctions($hook)`: the theme suggestions of a hook for
    /// this display.
    #[must_use]
    pub fn build_theme_functions(&self, hook: &str) -> Vec<String> {
        let id = &self.config.id;
        let display = &self.display_id;
        let plugin = self
            .config
            .display(display)
            .map(|d| d.plugin())
            .unwrap_or_default();
        let mut themes = vec![
            format!("{hook}__{id}__{display}"),
            format!("{hook}__{display}"),
        ];
        for tag in self
            .config
            .tag
            .split(',')
            .map(str::trim)
            .filter(|t| !t.is_empty())
        {
            let clean: String = tag
                .to_lowercase()
                .chars()
                .map(|c| {
                    if c.is_ascii_lowercase() || c.is_ascii_digit() {
                        c
                    } else {
                        '_'
                    }
                })
                .collect();
            themes.push(format!("{hook}__{clean}"));
        }
        if *display != plugin {
            themes.push(format!("{hook}__{id}__{plugin}"));
            themes.push(format!("{hook}__{plugin}"));
        }
        themes.push(format!("{hook}__{id}"));
        themes.push(hook.to_owned());
        themes
    }

    /// `FieldPluginBase::themeFunctions()` of a field.
    #[must_use]
    pub fn field_theme_functions(&self, field_id: &str) -> Vec<String> {
        let hook = "views_view_field";
        let id = &self.config.id;
        let display = &self.display_id;
        let plugin = self
            .config
            .display(display)
            .map(|d| d.plugin())
            .unwrap_or_default();
        let mut themes = vec![
            format!("{hook}__{id}__{display}__{field_id}"),
            format!("{hook}__{id}__{display}"),
            format!("{hook}__{display}__{field_id}"),
            format!("{hook}__{display}"),
        ];
        if *display != plugin {
            themes.push(format!("{hook}__{id}__{plugin}__{field_id}"));
            themes.push(format!("{hook}__{id}__{plugin}"));
            themes.push(format!("{hook}__{plugin}__{field_id}"));
            themes.push(format!("{hook}__{plugin}"));
        }
        themes.push(format!("{hook}__{id}__{field_id}"));
        themes.push(format!("{hook}__{id}"));
        themes.push(format!("{hook}__{field_id}"));
        themes.push(hook.to_owned());
        themes
    }
}

impl ViewExecutable {
    /// `Counter::getValue()` of the row at `index`: `counter_start - 1`,
    /// the rows of the previous pages (with a pager) and the row's number.
    #[must_use]
    pub fn counter_value(&self, options: &PhpArray, index: usize) -> i64 {
        let start = options
            .get("counter_start")
            .and_then(rupal_typed_data::php::to_string)
            .filter(|s| crate::handlers::php_is_numeric(s))
            .map_or(0, |s| s.trim().parse::<f64>().map_or(0, |f| f as i64) - 1);
        let mut count = start;
        if self.pager.use_pager() {
            let pages = self.pager.items_per_page * self.pager.current_page + self.pager.offset;
            count += i64::try_from(pages).unwrap_or(0);
        }
        count + i64::try_from(index).unwrap_or(0) + 1
    }

    /// `Result::render()`: the `content` with `@start`, `@end`,
    /// `@total`, `@label`, `@per_page`, `@current_page`,
    /// `@current_record_count` and `@page_count` replaced; nothing without
    /// rows unless the area shows on an empty view.
    #[must_use]
    pub fn result_summary(&self, options: &PhpArray, total: u64, rows: usize) -> Option<String> {
        let format = options
            .get("content")
            .and_then(rupal_typed_data::php::to_string)?;
        let current_page = i64::try_from(self.pager.current_page).unwrap_or(0) + 1;
        let per_page = i64::try_from(self.pager.items_per_page).unwrap_or(0);
        let total = if self.pager.use_count_query() {
            i64::try_from(total).unwrap_or(0)
        } else {
            i64::try_from(rows).unwrap_or(0)
        };
        let start_offset = i64::from(total != 0);
        let (page_count, start, end) = if per_page == 0 {
            (1, start_offset, total)
        } else {
            let page_count = (total + per_page - 1) / per_page;
            let total_count = (current_page * per_page).min(total);
            (
                page_count,
                (current_page - 1) * per_page + start_offset,
                total_count,
            )
        };
        let current_record_count = (end - start) + start_offset;
        let empty_shown = options
            .get("empty")
            .is_some_and(rupal_typed_data::php::to_bool);
        if total == 0 && !empty_shown {
            return None;
        }
        let label = rupal_component::html::escape(&self.config.label);
        let mut out = format;
        for (k, v) in [
            ("@start", start.to_string()),
            ("@end", end.to_string()),
            ("@total", total.to_string()),
            ("@label", label),
            ("@per_page", per_page.to_string()),
            ("@current_page", current_page.to_string()),
            ("@current_record_count", current_record_count.to_string()),
            ("@page_count", page_count.to_string()),
        ] {
            out = out.replace(k, &v);
        }
        Some(out)
    }

    /// `AccessPluginBase::access()` of the display's access plugin for an
    /// account (`none`, `perm`, `role`).
    ///
    /// # Errors
    ///
    /// An access plugin that is not ported.
    pub fn access(
        &self,
        roles: &[String],
        has_permission: &dyn Fn(&str) -> bool,
    ) -> Result<bool, ViewsError> {
        let display = self
            .config
            .display(&self.display_id)
            .ok_or_else(|| ViewsError::Config("display vanished".into()))?;
        let access = display.option_array("access");
        let options = match access.get("options") {
            Some(Value::Array(o)) => o.clone(),
            _ => PhpArray::new(),
        };
        let kind = access
            .get("type")
            .and_then(rupal_typed_data::php::to_string)
            .unwrap_or_else(|| "none".into());
        Ok(match kind.as_str() {
            "none" => true,
            "perm" => has_permission(
                &options
                    .get("perm")
                    .and_then(rupal_typed_data::php::to_string)
                    .unwrap_or_default(),
            ),
            // Role::access(): the account has one of the selected roles.
            "role" => match options.get("role") {
                Some(Value::Array(r)) => r.iter().any(|(_, v)| {
                    rupal_typed_data::php::to_bool(v)
                        && rupal_typed_data::php::to_string(v)
                            .is_some_and(|rid| roles.contains(&rid))
                }),
                _ => false,
            },
            other => return Err(ViewsError::NotPorted(format!("access plugin {other}"))),
        })
    }

    /// `ArgumentPluginBase::validateArgument()` with the `entity:<type>`
    /// validator: the entity exists and is viewable (published terms; the
    /// fail action "not found" fails the view).
    async fn validate_arguments(&mut self, conn: &Connection) -> Result<(), ViewsError> {
        let args = self.ctx.args.clone();
        for (i, a) in self.arguments.iter().enumerate() {
            let Some(v) = args.get(i) else { continue };
            let ok = match a.validator().as_str() {
                "entity:taxonomy_term" => {
                    let Ok(tid) = v.parse::<i64>() else {
                        self.failed = true;
                        return Ok(());
                    };
                    // The routed term is in the request's memory cache.
                    let status = match rupal_entity::memory_cache::field_value(
                        "taxonomy_term",
                        tid,
                        "status",
                        "value",
                    ) {
                        Some(v) => v.as_i64(),
                        None => conn
                            .fetch_all(
                                "SELECT [status] FROM {taxonomy_term_field_data} WHERE [tid] = :tid AND [default_langcode] = 1",
                                &rupal_database::args![":tid" => tid],
                            )
                            .await?
                            .first()
                            .and_then(|r| r.columns().first().and_then(|(_, v)| v.as_i64())),
                    };
                    status.is_some_and(|s| s == 1)
                }
                other if other.starts_with("entity:") => {
                    return Err(ViewsError::NotPorted(format!("argument validator {other}")));
                }
                // The other validators run in build().
                _ => true,
            };
            if !ok {
                self.failed = true;
            }
        }
        Ok(())
    }
}

/// `defaultActions($which)` without a default argument: `not found`
/// fails the view (404), `access denied` denies it (403), `empty`
/// executes it without a query.
///
/// # Errors
///
/// An action that is not ported (`summary`).
fn argument_action(
    action: &str,
    failed: &mut bool,
    denied: &mut bool,
    empty: &mut bool,
) -> Result<(), ViewsError> {
    match action {
        "not found" => *failed = true,
        "access denied" => *denied = true,
        "empty" => *empty = true,
        "ignore" => {}
        other => {
            return Err(ViewsError::NotPorted(format!(
                "argument default action {other}"
            )));
        }
    }
    Ok(())
}
