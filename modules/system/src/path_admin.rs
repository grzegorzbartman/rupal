//! URL aliases, the admin UI of the `path` module (the
//! module has no crate of its own): `PathAliasListBuilder`
//! (`entity.path_alias.collection`, `/admin/config/search/path`) with
//! `PathFilterForm`, `PathAliasForm` (add, edit) and the delete form.
//!
//! The list: 50 aliases a page sorted by alias (the click sort of the
//! header is not ported), filtered by `?search=` (`CONTAINS` on the alias),
//! a row whose path has another alias marked `warning`. The form: the
//! system path and the alias (`string_textfield`), the language as a value
//! without the language module (`und` for a new alias); the constraints of
//! `PathAlias` (leading slashes, `ValidPath`, `UniquePathAlias`) and
//! `PathAlias::preSave()` (the alias trimmed of white space and trailing
//! slashes). Saved and deleted through the content entity storage like
//! every alias Rupal writes (`path_alias` and `path_alias_revision` rows).

use std::sync::Arc;

use async_trait::async_trait;
use rupal_database::Value as DbValue;
use rupal_form::php::t;
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_page::admin_list::{self, arr, list, text};
use rupal_page::controller::{ControllerRequest, ControllerResponse};
use rupal_page::{PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};
use rupal_routing::PathValidator;

const COLLECTION: &str = "entity.path_alias.collection";
/// Aliases on one page (`EntityListBuilder::$limit`).
pub const LIMIT: u64 = 50;

/// One alias row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AliasRow {
    /// `id`.
    pub id: i64,
    /// `path`.
    pub path: String,
    /// `alias`.
    pub alias: String,
    /// `langcode`.
    pub langcode: String,
}

fn row_of(r: &rupal_database::Row) -> AliasRow {
    let s = |k: &str| {
        r.get(k)
            .map(|v| match v {
                DbValue::Int(i) => i.to_string(),
                other => other.as_str().unwrap_or_default().to_owned(),
            })
            .unwrap_or_default()
    };
    AliasRow {
        id: r.get("id").and_then(DbValue::as_i64).unwrap_or(0),
        path: s("path"),
        alias: s("alias"),
        langcode: s("langcode"),
    }
}

/// `getEntityIds()` + `load()`: the aliases of one page and the total.
///
/// # Errors
///
/// A database error.
pub async fn aliases(
    conn: &rupal_database::Connection,
    search: &str,
    page: u64,
) -> Result<(Vec<AliasRow>, u64), String> {
    let (filter, args) = if search.is_empty() {
        (String::new(), rupal_database::Args::new())
    } else {
        // `CONTAINS`: the `LIKE` operator of the database driver.
        let like = match conn.driver() {
            rupal_database::Driver::MySql => "LIKE :s ESCAPE '\\\\'",
            rupal_database::Driver::Sqlite => "LIKE :s ESCAPE '\\'",
            rupal_database::Driver::PgSql => "ILIKE :s",
        };
        (
            format!(" WHERE [alias] {like}"),
            rupal_database::args![":s" => format!("%{}%", rupal_database::escape_like(search))],
        )
    };
    let total = conn
        .fetch_all(
            &format!("SELECT COUNT(*) AS [c] FROM {{path_alias}}{filter}"),
            &args,
        )
        .await
        .map_err(|e| e.to_string())?
        .first()
        .and_then(|r| r.get("c").and_then(DbValue::as_i64))
        .unwrap_or(0);
    // `range()`: integers in the SQL (bound values would be quoted by the
    // MySQL emulated prepares).
    let offset = page * LIMIT;
    let rows = conn
        .fetch_all(
            &format!(
                "SELECT [id], [path], [alias], [langcode] FROM {{path_alias}}{filter} ORDER BY [alias] ASC, [id] ASC LIMIT {LIMIT} OFFSET {offset}"
            ),
            &args,
        )
        .await
        .map_err(|e| e.to_string())?;
    Ok((
        rows.iter().map(row_of).collect(),
        u64::try_from(total).unwrap_or(0),
    ))
}

/// `PathFilterForm`.
#[derive(Debug, Clone)]
pub struct PathFilterForm {
    /// The current search.
    pub keys: String,
}

#[async_trait]
impl FormInterface for PathFilterForm {
    fn form_id(&self) -> String {
        "path_admin_filter_form".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        form.insert(
            "#attributes",
            Value::Array(arr(&[("class", list(&["search-form"]))])),
        );
        let mut basic = arr(&[
            ("#type", Value::str("details")),
            ("#title", t("Filter aliases", &[])),
            ("#open", Value::Bool(true)),
            (
                "#attributes",
                Value::Array(arr(&[("class", list(&["container-inline"]))])),
            ),
        ]);
        basic.insert(
            "filter",
            Value::Array(arr(&[
                ("#type", Value::str("search")),
                ("#title", t("Path alias", &[])),
                ("#title_display", Value::str("invisible")),
                ("#default_value", Value::str(&self.keys)),
                ("#maxlength", Value::Int(128)),
                ("#size", Value::Int(25)),
            ])),
        );
        basic.insert(
            "submit",
            Value::Array(arr(&[
                ("#type", Value::str("submit")),
                ("#value", t("Filter", &[])),
            ])),
        );
        if !self.keys.is_empty() {
            basic.insert(
                "reset",
                Value::Array(arr(&[
                    ("#type", Value::str("submit")),
                    ("#value", t("Reset", &[])),
                    ("#submit", list(&["::resetForm"])),
                ])),
            );
        }
        form.insert("basic", Value::Array(basic));
        Ok(form)
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let search = text(state.get_value("filter")).trim().to_owned();
        let mut options = PhpArray::new();
        options.insert(
            "query",
            Value::Array(arr(&[("search", Value::str(&search))])),
        );
        state.redirect = Some(rupal_routing::Url::from_route(
            COLLECTION,
            PhpArray::new(),
            options,
        ));
        Ok(())
    }

    async fn call_method(
        &self,
        method: &str,
        form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        match method {
            "resetForm" => {
                state.set_redirect(COLLECTION, PhpArray::new());
                Ok(())
            }
            "submitForm" => self.submit_form(form, state, ctx).await,
            "validateForm" => self.validate_form(form, state, ctx).await,
            other => Err(rupal_form::FormError::UnknownCallback(format!("::{other}"))),
        }
    }
}

async fn list_page(
    ctx: &PageContext,
    request: &ControllerRequest,
) -> Result<ControllerResponse, PageError> {
    let keys = request
        .query
        .get("search")
        .map(rupal_form::php::to_str)
        .unwrap_or_default();
    let filter = PathFilterForm { keys: keys.clone() };
    let filter_form = match rupal_page::form::get_form(&filter, ctx, request).await? {
        Ok(f) => f,
        Err(response) => return Ok(response),
    };
    let conn = &request.services.conn;
    let current = ctx.pager.find_page(0).max(0);
    let (rows, total) = aliases(conn, &keys, u64::try_from(current).unwrap_or(0))
        .await
        .map_err(PageError::Setup)?;
    ctx.pager.create_pager(total, LIMIT, 0);
    let map = rupal_page::path_alias::AliasMap::load(conn)
        .await
        .map_err(|e| PageError::Setup(e.to_string()))?;
    let mut header = PhpArray::new();
    header.insert("alias", t("Alias", &[]));
    header.insert("path", t("System path", &[]));
    header.insert("operations", t("Operations", &[]));
    let mut table_rows = PhpArray::new();
    let destination = "/admin/config/search/path";
    for r in rows {
        let id = r.id.to_string();
        let link = |title: &str, uri: &str| {
            Value::Array(arr(&[(
                "data",
                Value::Array(arr(&[
                    ("#type", Value::str("link")),
                    ("#title", Value::str(title)),
                    (
                        "#url",
                        rupal_theme::values::url_value(&rupal_routing::Url {
                            target: rupal_routing::UrlTarget::Unrouted {
                                uri: format!("base:{}", uri.trim_start_matches('/')),
                                external: false,
                            },
                            options: PhpArray::new(),
                        }),
                    ),
                ])),
            )]))
        };
        let ops = vec![
            (
                "edit",
                admin_list::operation(
                    t("Edit", &[]),
                    &admin_list::route_url(
                        "entity.path_alias.edit_form",
                        &[("path_alias", &id)],
                        Some(destination),
                    ),
                ),
            ),
            (
                "delete",
                admin_list::operation(
                    t("Delete", &[]),
                    &admin_list::route_url(
                        "entity.path_alias.delete_form",
                        &[("path_alias", &id)],
                        Some(destination),
                    ),
                ),
            ),
        ];
        let mut data = PhpArray::new();
        data.insert("alias", link(&r.alias, &r.alias));
        data.insert("path", link(&r.path, &r.path));
        data.insert("operations", admin_list::operations_cell(ops, &ctx.theme));
        // `PathAliasListBuilder::buildRow()`: the row keyed by the alias ID;
        // another alias of the same path is the current one: the row is
        // marked `warning`.
        let mut row = PhpArray::new();
        row.insert("data", Value::Array(data));
        if map.alias_by_path(&r.path, &r.langcode) != r.alias {
            row.insert("class", list(&["warning"]));
        }
        table_rows.insert(r.id, Value::Array(row));
    }
    let add = rupal_page::config_form::route_path(
        ctx,
        &request.services.routes,
        "entity.path_alias.add_form",
    )?;
    let table = admin_list::table(
        ctx,
        header,
        table_rows,
        t(
            "No path aliases available. <a href=\":link\">Add URL alias</a>.",
            &[(":link", Value::str(&add))],
        ),
    );
    let mut build = PhpArray::new();
    build.insert("path_admin_filter_form", Value::Array(filter_form));
    build.insert("table", Value::Array(table));
    build.insert(
        "pager",
        Value::Array(arr(&[("#type", Value::str("pager"))])),
    );
    build.insert("#cache", Value::Array(arr(&[("max-age", Value::Int(0))])));
    admin_list::page(&build)
}

rupal_page::request_controller!(
    /// `entity_list.path_alias` (`entity.path_alias.collection`).
    PathAliasListController,
    "entity_list.path_alias",
    |ctx, request| { list_page(ctx, request).await }
);

/// `PathAliasForm`.
pub struct PathAliasForm {
    /// The alias (`None`: a new one).
    pub alias: Option<AliasRow>,
    /// `langcode` of a new alias.
    pub langcode: String,
    /// The path validator of the request.
    pub validator: rupal_page::path_validator::PagePathValidator,
    /// The request services.
    pub services: rupal_page::RequestServices,
}

impl std::fmt::Debug for PathAliasForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PathAliasForm")
            .field("alias", &self.alias)
            .finish_non_exhaustive()
    }
}

fn string_widget(title: &str, description: &str, value: &str, weight: i64) -> Value {
    let mut item = arr(&[
        ("#type", Value::str("textfield")),
        ("#title", t(title, &[])),
        ("#description", t(description, &[])),
        ("#default_value", Value::str(value)),
        ("#size", Value::Int(45)),
        ("#maxlength", Value::Int(255)),
        ("#required", Value::Bool(true)),
    ]);
    item.insert("#weight", Value::Int(weight));
    let mut widget = arr(&[
        ("#type", Value::str("container")),
        ("#weight", Value::Int(weight)),
    ]);
    widget.insert("0", Value::Array(arr(&[("value", Value::Array(item))])));
    Value::Array(widget)
}

#[async_trait]
impl FormInterface for PathAliasForm {
    fn form_id(&self) -> String {
        // EntityForm::getFormId(): the `default` operation.
        "path_alias_form".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        form.insert("#tree", Value::Bool(true));
        let (path, alias, langcode) = self
            .alias
            .as_ref()
            .map(|a| (a.path.clone(), a.alias.clone(), a.langcode.clone()))
            .unwrap_or_else(|| (String::new(), String::new(), self.langcode.clone()));
        // `language_select` without the language module: a value.
        form.insert(
            "langcode",
            Value::Array(arr(&[(
                "0",
                Value::Array(arr(&[(
                    "value",
                    Value::Array(arr(&[
                        ("#type", Value::str("value")),
                        ("#value", Value::str(&langcode)),
                    ])),
                )])),
            )])),
        );
        form.insert(
            "path",
            string_widget(
                "System path",
                "Specify the existing path you wish to alias. For example: /node/28, /forum/1, /taxonomy/term/1.",
                &path,
                5,
            ),
        );
        form.insert(
            "alias",
            string_widget(
                "URL alias",
                "Specify an alternative path by which this data can be accessed. For example, type \"/about\" when writing an about page.",
                &alias,
                10,
            ),
        );
        let mut actions = arr(&[("#type", Value::str("actions"))]);
        actions.insert(
            "submit",
            Value::Array(arr(&[
                ("#type", Value::str("submit")),
                ("#value", t("Save", &[])),
                ("#button_type", Value::str("primary")),
            ])),
        );
        if let Some(a) = &self.alias {
            let url = admin_list::route_url(
                "entity.path_alias.delete_form",
                &[("path_alias", &a.id.to_string())],
                None,
            );
            actions.insert(
                "delete",
                Value::Array(arr(&[
                    ("#type", Value::str("link")),
                    ("#title", t("Delete", &[])),
                    (
                        "#attributes",
                        Value::Array(arr(&[("class", list(&["button", "button--danger"]))])),
                    ),
                    ("#url", rupal_theme::values::url_value(&url)),
                ])),
            );
        }
        form.insert("actions", Value::Array(actions));
        Ok(form)
    }

    async fn validate_form(
        &self,
        form: &mut PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let value = |state: &FormState, field: &str| {
            state
                .get_value(field)
                .and_then(Value::as_array)
                .and_then(|a| a.get(0))
                .and_then(Value::as_array)
                .map(|i| text(i.get("value")))
                .unwrap_or_default()
        };
        // The constraints see the submitted values; PathAlias::preSave()
        // trims the alias only when it saves.
        let path = value(state, "path");
        let alias = value(state, "alias");
        let element = |field: &str| {
            rupal_form::php::get(form, field)
                .and_then(Value::as_array)
                .and_then(|f| f.get(0))
                .and_then(Value::as_array)
                .and_then(|f| f.get("value"))
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default()
        };
        if !path.starts_with('/') {
            state.set_error(
                &element("path"),
                t("The source path has to start with a slash.", &[]),
            )?;
        } else if self
            .validator
            .url_if_valid_without_access_check(&path)
            .is_none()
        {
            state.set_error(
                &element("path"),
                t(
                    "Either the path '%link_path' is invalid or you do not have access to it.",
                    &[("%link_path", Value::str(&path))],
                ),
            )?;
        }
        if !alias.starts_with('/') {
            state.set_error(
                &element("alias"),
                t("The alias path has to start with a slash.", &[]),
            )?;
        }
        // UniquePathAlias (on the value PathAlias::preSave() stores).
        let alias = trim_alias(&alias);
        let langcode = self
            .alias
            .as_ref()
            .map_or_else(|| self.langcode.clone(), |a| a.langcode.clone());
        let mut sql = "SELECT [alias] FROM {path_alias} WHERE [alias] = :a AND [langcode] = :l AND [path] <> :p".to_owned();
        let mut args =
            rupal_database::args![":a" => alias.clone(), ":l" => langcode, ":p" => path.clone()];
        if let Some(a) = &self.alias {
            sql.push_str(" AND [id] <> :id");
            args.add(":id", a.id);
        }
        let existing = self
            .services
            .conn
            .fetch_all(&format!("{sql} LIMIT 1"), &args)
            .await
            .map_err(|e| rupal_form::FormError::Database(e.to_string()))?;
        if let Some(row) = existing.first() {
            let stored = row
                .get("alias")
                .and_then(DbValue::as_str)
                .unwrap_or_default()
                .to_owned();
            let message = if stored == alias {
                t(
                    "The alias %alias is already in use in this language.",
                    &[("%alias", Value::str(&alias))],
                )
            } else {
                t(
                    "The alias %alias could not be added because it is already in use in this language with different capitalization: %stored_alias.",
                    &[
                        ("%alias", Value::str(&alias)),
                        ("%stored_alias", Value::str(&stored)),
                    ],
                )
            };
            state.set_error(&element("alias"), message)?;
        }
        Ok(())
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let value = |field: &str| {
            state
                .get_value(field)
                .and_then(Value::as_array)
                .and_then(|a| a.get(0))
                .and_then(Value::as_array)
                .map(|i| text(i.get("value")))
                .unwrap_or_default()
        };
        let path = value("path");
        let alias = trim_alias(&value("alias"));
        save_alias(
            &self.services,
            self.alias.as_ref().map(|a| a.id),
            &path,
            &alias,
            &self.langcode,
        )
        .await
        .map_err(rupal_form::FormError::Database)?;
        ctx.messenger
            .add_message(t("The alias has been saved.", &[]), "status");
        state.set_redirect(COLLECTION, PhpArray::new());
        Ok(())
    }
}

/// `PathAlias::preSave()`: white space and trailing slashes (and
/// backslashes) trimmed from the alias.
#[must_use]
pub fn trim_alias(alias: &str) -> String {
    alias.trim().trim_end_matches(['\\', '/']).to_owned()
}

/// Creates (`id` `None`) or updates a `path_alias` entity.
///
/// # Errors
///
/// A database error.
pub async fn save_alias(
    services: &rupal_page::RequestServices,
    id: Option<i64>,
    path: &str,
    alias: &str,
    langcode: &str,
) -> Result<(), String> {
    use rupal_entity::save::SaveContext;
    use rupal_entity::sql::SqlContentEntityStorage;
    let t =
        rupal_entity::entity_type::entity_type("path_alias").ok_or("no path_alias entity type")?;
    let storage = SqlContentEntityStorage::new(&services.conn, t)
        .await
        .map_err(|e| e.to_string())?;
    let ctx = SaveContext {
        time: services.time.as_ref(),
        current_user: i64::try_from(services.session.uid()).unwrap_or(0),
        default_langcode: langcode,
    };
    let mut entity = match id {
        None => storage
            .create(
                &[
                    ("path".into(), Value::str(path)),
                    ("alias".into(), Value::str(alias)),
                    ("langcode".into(), Value::str(langcode)),
                ],
                &ctx,
            )
            .await
            .map_err(|e| e.to_string())?,
        Some(id) => {
            let mut e = storage
                .load_entity(id)
                .await
                .map_err(|e| e.to_string())?
                .ok_or_else(|| format!("no path alias {id}"))?;
            storage.set_php(&mut e, "path", &Value::str(path));
            storage.set_php(&mut e, "alias", &Value::str(alias));
            e
        }
    };
    storage
        .save(&mut entity, &ctx)
        .await
        .map_err(|e| e.to_string())?;
    rupal_page::config_entity::invalidate(&services.conn, &["route_match".to_owned()]).await
}

/// `PathAlias::delete()`: the `path_alias` row and its revisions.
///
/// # Errors
///
/// A database error.
pub async fn delete_alias(conn: &rupal_database::Connection, id: i64) -> Result<(), String> {
    for table in ["path_alias_revision", "path_alias"] {
        conn.query(
            &format!("DELETE FROM {{{table}}} WHERE [id] = :id"),
            &rupal_database::args![":id" => id],
        )
        .await
        .map_err(|e| e.to_string())?;
    }
    rupal_page::config_entity::invalidate(conn, &["path_alias_list".to_owned()]).await
}

async fn load_alias(ctx: &PageContext, request: &ControllerRequest) -> Result<AliasRow, PageError> {
    let id: i64 = ctx
        .request
        .raw_parameter("path_alias")
        .and_then(|i| i.parse().ok())
        .ok_or(PageError::NotFound)?;
    let rows = request
        .services
        .conn
        .fetch_all(
            "SELECT [id], [path], [alias], [langcode] FROM {path_alias} WHERE [id] = :id",
            &rupal_database::args![":id" => id],
        )
        .await
        .map_err(|e| PageError::Setup(e.to_string()))?;
    rows.first().map(row_of).ok_or(PageError::NotFound)
}

async fn form_page(
    ctx: &PageContext,
    request: &Arc<ControllerRequest>,
) -> Result<ControllerResponse, PageError> {
    let alias = if ctx.request.raw_parameter("path_alias").is_some() {
        Some(load_alias(ctx, request).await?)
    } else {
        None
    };
    let is_new = alias.is_none();
    let form = PathAliasForm {
        alias,
        // PathAlias: `langcode` defaults to LANGCODE_NOT_SPECIFIED.
        langcode: if ctx.module_exists("language") {
            ctx.config
                .string("system.site", &["default_langcode"])
                .unwrap_or_else(|| "en".into())
        } else {
            "und".into()
        },
        validator: rupal_page::path_validator::PagePathValidator::new(
            ctx,
            &request.services.routes,
        ),
        services: request.services.clone(),
    };
    let mut response = admin_list::form(&form, ctx, request).await?;
    if let ControllerResponse::Page(page) = &mut response {
        // EntityController::addTitle()/editTitle().
        page.title = Some(if is_new {
            t(
                "Add @entity-type",
                &[("@entity-type", Value::str("URL alias"))],
            )
        } else {
            t(
                "Edit %label",
                &[(
                    "%label",
                    Value::str(
                        &form
                            .alias
                            .as_ref()
                            .map(|a| a.alias.clone())
                            .unwrap_or_default(),
                    ),
                )],
            )
        });
    }
    Ok(response)
}

rupal_page::request_controller!(
    /// `entity_form.path_alias.default` (`entity.path_alias.add_form`, `entity.path_alias.edit_form`).
    PathAliasFormController,
    "entity_form.path_alias.default",
    |ctx, request| { form_page(ctx, request).await }
);

/// `ContentEntityDeleteForm` of a path alias.
#[derive(Debug, Clone)]
pub struct PathAliasDeleteForm {
    /// The alias.
    pub alias: AliasRow,
    /// The database.
    pub conn: Arc<rupal_database::Connection>,
    /// The log context.
    pub log: rupal_page::config_entity::LogContext,
}

#[async_trait]
impl FormInterface for PathAliasDeleteForm {
    fn form_id(&self) -> String {
        "path_alias_delete_form".into()
    }

    async fn build_form(
        &self,
        form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let cancel = rupal_routing::Url::from_route(COLLECTION, PhpArray::new(), PhpArray::new());
        Ok(rupal_page::config_entity::confirm_form(
            form,
            t(
                "Are you sure you want to delete the @entity-type %label?",
                &[
                    ("@entity-type", Value::str("URL alias")),
                    ("%label", Value::str(&self.alias.alias)),
                ],
            ),
            t("Delete", &[]),
            &cancel,
        ))
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        delete_alias(&self.conn, self.alias.id)
            .await
            .map_err(rupal_form::FormError::Database)?;
        rupal_page::config_entity::invalidate(&self.conn, &["route_match".to_owned()])
            .await
            .map_err(rupal_form::FormError::Database)?;
        // PathAlias::label() is the alias.
        let label = self.alias.alias.clone();
        ctx.messenger.add_message(
            t(
                "The @entity-type %label has been deleted.",
                &[
                    ("@entity-type", Value::str("URL alias")),
                    ("%label", Value::str(&label)),
                ],
            ),
            "status",
        );
        self.log
            .log(
                &self.conn,
                rupal_logger::RfcLogLevel::Info,
                "path_alias",
                "The @entity-type %label has been deleted.",
                &[("@entity-type", "URL alias".into()), ("%label", label)],
                "",
            )
            .await;
        state.set_redirect(COLLECTION, PhpArray::new());
        Ok(())
    }
}

rupal_page::request_controller!(
    /// `entity_form.path_alias.delete` (`entity.path_alias.delete_form`).
    PathAliasDeleteController,
    "entity_form.path_alias.delete",
    |ctx, request| {
        let form = PathAliasDeleteForm {
            alias: load_alias(ctx, request).await?,
            conn: Arc::clone(&request.services.conn),
            log: rupal_page::config_entity::LogContext::of(ctx, request),
        };
        admin_list::form(&form, ctx, request).await
    }
);

/// `$path_alias->delete()` by ID for the "Delete all URL aliases" batch of
/// the uninstall page.
fn delete_registered<'a>(
    _ctx: &'a PageContext,
    request: &'a ControllerRequest,
    id: i64,
) -> rupal_page::entity_delete::DeleteFuture<'a> {
    Box::pin(delete_alias(&request.services.conn, id))
}

inventory::submit! {
    rupal_page::entity_delete::EntityDelete {
        entity_type: "path_alias",
        delete: delete_registered,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pre_save_trims_the_alias() {
        assert_eq!(trim_alias("  /about/ "), "/about");
        assert_eq!(trim_alias("/a\\/"), "/a");
        assert_eq!(trim_alias("/"), "");
    }
}

/// `PathHooks::help()` (the path module has no crate; its module help page
/// is [`crate::core_help::path`]).
#[rupal_hook::hook(rupal_page::help::Help, module = "path")]
pub fn path_help(args: &mut rupal_page::help::HelpArgs<'_>) -> rupal_page::help::HelpOutput {
    Ok(match args.route_name {
        "help.page.path" => Some(crate::core_help::path(&*args)),
        "entity.path_alias.collection" => Some(format!(
            "<p>{}</p>",
            rupal_form::php::to_str(&t(
                "An alias defines a different name for an existing URL path - for example, the alias 'about' for the URL path 'node/1'. A URL path can have multiple aliases.",
                &[],
            ))
        )),
        "entity.path_alias.add_form" => Some(format!(
            "<p>{}</p>",
            rupal_form::php::to_str(&t(
                "Enter the path you wish to create the alias for, followed by the name of the new alias.",
                &[],
            ))
        )),
        _ => None,
    })
}
