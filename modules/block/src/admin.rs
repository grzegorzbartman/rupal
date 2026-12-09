//! The block admin UI (`docs/guides/modules/block.md`):
//! `BlockListBuilder` (the block layout form), `BlockLibraryController`,
//! `BlockForm` (place and configure), `BlockDeleteForm` and
//! `BlockController::performOperation()` (enable, disable).
//!
//! Config writes go through the cached config storage and invalidate
//! the cache tags PHP invalidates (`config:block.block.<id>`,
//! `config:block_list`).

use std::borrow::Cow;
use std::sync::Arc;

use async_trait::async_trait;
use rupal_form::php::{self, list, set, t};
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_page::controller::{Controller, ControllerDefinition, HtmlController};
use rupal_page::{
    ControllerFuture, ControllerRequest, ControllerResponse, MainContent, PageContext, PageError,
    RequestServices,
};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};
use rupal_routing::{Url, UrlTarget};

use crate::block_definitions::BLOCK_DEFINITIONS;

/// One block plugin definition.
#[derive(Debug, Clone)]
pub struct PluginInfo {
    /// Plugin ID.
    pub id: String,
    /// `admin_label`.
    pub admin_label: String,
    /// `category`.
    pub category: String,
    /// `provider`.
    pub provider: String,
    /// Settings that the plugin adds to `settings` after `provider`
    /// (`defaultConfiguration()`: `view_mode` of content blocks).
    pub extra_settings: Vec<(String, Value)>,
    /// `config_dependencies['content']` of the derivative (content blocks).
    pub content_dependencies: Vec<String>,
}

/// The declared block plugin definitions (`block_definitions.rs`). The
/// admin label is a `TranslatableMarkup` in PHP: it is translated in the
/// request's language (and Rupal's product wording applies).
pub fn plugin_definitions() -> Vec<PluginInfo> {
    BLOCK_DEFINITIONS
        .iter()
        .map(|(id, admin_label, category, provider)| PluginInfo {
            id: (*id).to_owned(),
            admin_label: rupal_string_translation::translate(admin_label, "").into_owned(),
            category: (*category).to_owned(),
            provider: (*provider).to_owned(),
            extra_settings: Vec::new(),
            content_dependencies: Vec::new(),
        })
        .collect()
}

fn plugin_info(id: &str) -> Option<PluginInfo> {
    plugin_definitions().into_iter().find(|d| d.id == id)
}

/// The content block derivatives (`block_content:<uuid>`,
/// `Drupal\block_content\Plugin\Derivative\BlockContent`): one per
/// reusable `block_content` entity. Derivers are synchronous and see no
/// content in Rupal, so the block admin reads the rows.
///
/// # Errors
///
/// A database error.
pub async fn content_block_definitions(
    conn: &rupal_database::Connection,
    modules: &[String],
) -> Result<Vec<PluginInfo>, String> {
    if !modules.iter().any(|m| m == "block_content") {
        return Ok(Vec::new());
    }
    let rows = conn
        .fetch_all(
            "SELECT [b].[uuid], [d].[info], [d].[type], [d].[id] FROM {block_content} [b] INNER JOIN {block_content_field_data} [d] ON [d].[id] = [b].[id] AND [d].[default_langcode] = 1 WHERE [d].[reusable] = 1 ORDER BY [d].[id]",
            &rupal_database::Args::default(),
        )
        .await
        .map_err(|e| e.to_string())?;
    let text = |r: &rupal_database::Row, k: &str| {
        r.get(k)
            .and_then(rupal_database::Value::to_php_string)
            .unwrap_or_default()
    };
    Ok(rows
        .iter()
        .map(|r| {
            let uuid = text(r, "uuid");
            let bundle = text(r, "type");
            PluginInfo {
                id: format!("block_content:{uuid}"),
                admin_label: text(r, "info"),
                category: "Content block".into(),
                provider: "block_content".into(),
                extra_settings: vec![("view_mode".into(), Value::str("full"))],
                content_dependencies: vec![format!("block_content:{bundle}:{uuid}")],
            }
        })
        .collect())
}

/// [`plugin_info`], or a content block derivative from the database.
async fn plugin_info_async(
    conn: &rupal_database::Connection,
    modules: &[String],
    id: &str,
) -> Result<Option<PluginInfo>, PageError> {
    if let Some(p) = plugin_info(id) {
        return Ok(Some(p));
    }
    if !id.starts_with("block_content:") {
        return Ok(None);
    }
    Ok(content_block_definitions(conn, modules)
        .await
        .map_err(setup)?
        .into_iter()
        .find(|d| d.id == id))
}

fn arr(pairs: &[(&str, Value)]) -> PhpArray {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    a
}

fn setup(e: impl std::fmt::Display) -> PageError {
    PageError::Setup(e.to_string())
}

fn form_err(e: impl std::fmt::Display) -> rupal_form::FormError {
    rupal_form::FormError::Database(e.to_string())
}

/// `Theme::listVisibleRegions()` of a theme: `regions` minus
/// `regions_hidden` (plus the always hidden `page_top`, `page_bottom`),
/// with their labels, from the theme's declared info;
/// a Rupal theme declares its regions in Rust.
pub fn visible_regions(_ctx: &PageContext, theme: &str) -> Vec<(String, String)> {
    if let Some(t) = rupal_template::theme(theme) {
        return t
            .regions
            .iter()
            .filter(|(k, _)| !matches!(*k, "page_top" | "page_bottom"))
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
    }
    let Some(info) = rupal_extension::find(theme).map(rupal_extension::Extension::info_array)
    else {
        return Vec::new();
    };
    let mut hidden: Vec<String> = vec!["page_top".into(), "page_bottom".into()];
    if let Some(Value::Array(h)) = info.get("regions_hidden") {
        hidden.extend(h.iter().map(|(_, v)| php::to_str(v)));
    }
    match info.get("regions") {
        Some(Value::Array(r)) => r
            .iter()
            .map(|(k, v)| (php::key_str(k), php::to_str(v)))
            .filter(|(k, _)| !hidden.contains(k))
            .collect(),
        // A theme without `regions` (stark) has the default regions.
        _ => rupal_config::schema::THEME_DEFAULT_REGIONS
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .filter(|(k, _)| !hidden.contains(k))
            .collect(),
    }
}

/// The `block.block.*` config entities of a theme (raw data), sorted like
/// `EntityListBuilder::load()` (`Block::sort()`: enabled first, weight,
/// label).
fn theme_blocks(ctx: &PageContext, theme: &str) -> Vec<PhpArray> {
    let mut blocks: Vec<PhpArray> = ctx
        .config
        .with_prefix("block.block.")
        .map(|(_, d)| d.clone())
        .filter(|d| d.get("theme").map(php::to_str).as_deref() == Some(theme))
        .collect();
    blocks.sort_by_key(|a| php::str_of(a, "id"));
    let status = |d: &PhpArray| i64::from(php::truthy(d, "status"));
    let weight = |d: &PhpArray| d.get("weight").map_or(0, |w| w.as_int().unwrap_or(0));
    let label = |d: &PhpArray| {
        php::get(&php::arr(d, "settings"), "label")
            .map(php::to_str)
            .unwrap_or_default()
    };
    blocks.sort_by(|a, b| {
        (status(b) - status(a))
            .cmp(&0)
            .then((weight(a) - weight(b)).cmp(&0))
            .then_with(|| label(a).cmp(&label(b)))
    });
    blocks
}

fn link_attrs_dialog() -> Value {
    Value::Array(arr(&[
        ("class", list(&["use-ajax"])),
        ("data-dialog-type", Value::str("modal")),
        (
            "data-dialog-options",
            Value::str(&rupal_page::json::encode(&Value::Array(arr(&[(
                "width",
                Value::Int(880),
            )])))),
        ),
    ]))
}

fn route_url(route: &str, params: PhpArray, query: PhpArray) -> Value {
    let mut options = PhpArray::new();
    if !query.is_empty() {
        options.insert("query", Value::Array(query));
    }
    rupal_theme::values::url_value(&Url::from_route(route, params, options))
}

/// `ConfigEntityListBuilder::getDefaultOperations()` of a block with
/// `BlockListBuilder`'s titles: Configure, Enable/Disable, Remove; each URL
/// with `?destination=` (`ensureDestination()`). `token`: the CSRF token of
/// the enable/disable route (`RouteProcessorCsrf`).
/// `path_prefix`: the language prefix of the URL language (`de/`):
/// the routed enable/disable URL gets it from the outbound processors.
fn block_operations(
    id: &str,
    label: &str,
    status: bool,
    destination: &str,
    token: &str,
    path_prefix: &str,
) -> Value {
    let dest = || arr(&[("destination", Value::str(destination))]);
    let params = || arr(&[("block", Value::str(id))]);
    let mut links = PhpArray::new();
    links.insert(
        "edit",
        Value::Array(arr(&[
            ("title", t("Configure", &[])),
            ("weight", Value::Int(10)),
            (
                "attributes",
                Value::Array(arr(&[(
                    "aria-label",
                    t("Edit @label", &[("@label", Value::str(label))]),
                )])),
            ),
            ("url", route_url("entity.block.edit_form", params(), dest())),
        ])),
    );
    let op = if status { "disable" } else { "enable" };
    let mut q = dest();
    q.insert("token", Value::str(token));
    let op_url = Url {
        target: UrlTarget::Unrouted {
            uri: format!("base:{path_prefix}admin/structure/block/manage/{id}/{op}"),
            external: false,
        },
        options: arr(&[("query", Value::Array(q))]),
    };
    let op_link = Value::Array(arr(&[
        ("title", t(if status { "Disable" } else { "Enable" }, &[])),
        ("weight", Value::Int(if status { 40 } else { -10 })),
        ("url", rupal_theme::values::url_value(&op_url)),
    ]));
    let mut delete_attrs = arr(&[(
        "aria-label",
        t("Delete @label", &[("@label", Value::str(label))]),
    )]);
    if let Value::Array(d) = link_attrs_dialog() {
        for (k, v) in d.iter() {
            delete_attrs.insert(k.clone(), v.clone());
        }
    }
    let delete = Value::Array(arr(&[
        ("title", t("Remove", &[])),
        ("weight", Value::Int(100)),
        ("attributes", Value::Array(delete_attrs)),
        (
            "url",
            route_url("entity.block.delete_form", params(), dest()),
        ),
    ]));
    // uasort() by weight: enable (-10) comes first.
    let mut sorted = PhpArray::new();
    if !status {
        sorted.insert("enable", op_link.clone());
    }
    for (k, v) in links.iter() {
        sorted.insert(k.clone(), v.clone());
    }
    if status {
        sorted.insert("disable", op_link);
    }
    sorted.insert("delete", delete);
    Value::Array(arr(&[
        ("#type", Value::str("operations")),
        ("#links", Value::Array(sorted)),
    ]))
}

/// Saves a block config entity (`Config::save()` through the cached
/// storage) and invalidates the tags PHP invalidates (journey: a new block
/// only `config:block_list`, an update also `config:block.block.<id>`).
async fn save_block(
    services: &RequestServices,
    data: &PhpArray,
    is_new: bool,
) -> Result<(), String> {
    let id = php::str_of(data, "id");
    let name = format!("block.block.{id}");
    let storage = rupal_config::DatabaseStorage::cached(&services.conn);
    storage
        .write("", &name, &Value::Array(data.clone()))
        .await
        .map_err(|e| e.to_string())?;
    // A new config object invalidates no tag of its own (`Config::save()`
    // only for existing config); `invalidateTagsOnSave()`: the list tag, and
    // the entity tag on update.
    let tags = if is_new {
        vec!["config:block_list".to_owned()]
    } else {
        vec![format!("config:{name}"), "config:block_list".to_owned()]
    };
    rupal_cache::invalidate_tags_now(&services.conn, &tags)
        .await
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// `Block::create()` + `BlockForm` values: the config data in PHP's key
/// order and types.
/// The values of a block that `BlockForm` saves.
struct BlockValues<'a> {
    uuid: &'a str,
    id: &'a str,
    theme: &'a str,
    region: &'a str,
    weight: i64,
    label: &'a str,
    label_display: &'a str,
    status: bool,
}

fn block_config(v: &BlockValues<'_>, plugin: &PluginInfo) -> PhpArray {
    let BlockValues {
        uuid,
        id,
        theme,
        region,
        weight,
        label,
        label_display,
        status,
    } = *v;
    let mut deps = PhpArray::new();
    if !plugin.content_dependencies.is_empty() {
        let c: Vec<&str> = plugin
            .content_dependencies
            .iter()
            .map(String::as_str)
            .collect();
        deps.insert("content", list(&c));
    }
    deps.insert("module", list(&[plugin.provider.as_str()]));
    deps.insert("theme", list(&[theme]));
    let mut settings = arr(&[
        ("id", Value::str(&plugin.id)),
        ("label", Value::str(label)),
        ("label_display", Value::str(label_display)),
        ("provider", Value::str(&plugin.provider)),
    ]);
    for (k, v) in &plugin.extra_settings {
        settings.insert(k.as_str(), v.clone());
    }
    arr(&[
        ("uuid", Value::str(uuid)),
        ("langcode", Value::str("en")),
        ("status", Value::Bool(status)),
        ("dependencies", Value::Array(deps)),
        ("id", Value::str(id)),
        ("theme", Value::str(theme)),
        ("region", Value::str(region)),
        ("weight", Value::Int(weight)),
        ("provider", Value::Null),
        ("plugin", Value::str(&plugin.id)),
        ("settings", Value::Array(settings)),
        ("visibility", Value::Array(PhpArray::new())),
    ])
}

use rupal_page::form::run_form;

/// The CSRF token of a path (`CsrfTokenGenerator::get()`).
async fn csrf(req: &ControllerRequest, path: &str) -> Result<String, PageError> {
    req.services
        .csrf
        .get(req.services.session.as_ref(), path)
        .await
        .map_err(setup)
}

// ---------------------------------------------------------------------
// BlockListBuilder.

/// `BlockListBuilder` as a form (`block_admin_display_form`).
#[derive(Clone)]
pub struct BlockListForm {
    theme: String,
    regions: Vec<(String, String)>,
    blocks: Vec<PhpArray>,
    tokens: Vec<(String, String)>,
    destination: String,
    path_prefix: String,
    placement: Option<String>,
    services: RequestServices,
}

impl std::fmt::Debug for BlockListForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("BlockListForm")
    }
}

#[async_trait]
impl FormInterface for BlockListForm {
    fn form_id(&self) -> String {
        "block_admin_display_form".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let attached = php::arr_mut(&mut form, "#attached");
        for lib in [
            rupal_template::library_map::core::DRUPAL_TABLEHEADER,
            "block/drupal.block",
            "block/drupal.block.admin",
        ] {
            php::push(attached, "library", Value::str(lib));
        }
        php::push(
            php::arr_mut(&mut form, "#attributes"),
            "class",
            Value::str("clearfix"),
        );
        let blocks = self.blocks_form();
        set(&mut form, "blocks", Value::Array(blocks));
        let mut actions = arr(&[
            ("#tree", Value::Bool(false)),
            ("#type", Value::str("actions")),
        ]);
        actions.insert(
            "submit",
            Value::Array(arr(&[
                ("#type", Value::str("submit")),
                ("#value", t("Save blocks", &[])),
                ("#button_type", Value::str("primary")),
            ])),
        );
        set(&mut form, "actions", Value::Array(actions));
        Ok(form)
    }

    async fn validate_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        if state
            .get_value("blocks")
            .is_none_or(|v| !matches!(v, Value::Array(a) if !a.is_empty()))
        {
            state.set_error_by_name("blocks", t("No blocks settings to update.", &[]))?;
        }
        Ok(())
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let Some(Value::Array(values)) = state.get_value("blocks").cloned() else {
            return Ok(());
        };
        // loadMultipleOverrideFree(array_keys($blocks)): storage order.
        let mut ids: Vec<String> = values.iter().map(|(k, _)| php::key_str(k)).collect();
        ids.sort();
        for id in ids {
            let Some(mut data) = self
                .blocks
                .iter()
                .find(|b| php::str_of(b, "id") == id)
                .cloned()
            else {
                continue;
            };
            let Some(Value::Array(v)) = values.get(id.as_str()) else {
                continue;
            };
            let weight = v
                .get("weight")
                .map(|w| php::to_str(w).parse::<i64>().unwrap_or(0))
                .unwrap_or(0);
            data.insert("weight", Value::Int(weight));
            data.insert(
                "region",
                Value::str(&v.get("region").map(php::to_str).unwrap_or_default()),
            );
            save_block(&self.services, &data, false)
                .await
                .map_err(form_err)?;
        }
        ctx.messenger
            .add_message(t("The block settings have been updated.", &[]), "status");
        Ok(())
    }
}

impl BlockListForm {
    fn blocks_form(&self) -> PhpArray {
        let defs = plugin_definitions();
        let mut table = arr(&[
            ("#type", Value::str("table")),
            (
                "#header",
                Value::Array({
                    let mut h = PhpArray::new();
                    for x in ["Block", "Category", "Region", "Weight", "Operations"] {
                        h.push(t(x, &[]));
                    }
                    h
                }),
            ),
            (
                "#attributes",
                Value::Array(arr(&[("id", Value::str("blocks"))])),
            ),
        ]);
        let n = i64::try_from(self.blocks.len()).unwrap_or(0);
        // round(count / 2): PHP rounds half away from zero.
        let delta = (n + 1) / 2;
        if let Some(p) = &self.placement {
            php::arr_mut(php::arr_mut(&mut table, "#attached"), "drupalSettings")
                .insert("blockPlacement", Value::str(p));
        }
        let mut region_options = PhpArray::new();
        for (r, l) in &self.regions {
            region_options.insert(r.as_str(), Value::str(l));
        }
        for (region, title) in &self.regions {
            let drag = php::arr_mut(&mut table, "#tabledrag");
            drag.push(Value::Array(arr(&[
                ("action", Value::str("match")),
                ("relationship", Value::str("sibling")),
                ("group", Value::str("block-region-select")),
                ("subgroup", Value::str(&format!("block-region-{region}"))),
                ("hidden", Value::Bool(false)),
            ])));
            drag.push(Value::Array(arr(&[
                ("action", Value::str("order")),
                ("relationship", Value::str("sibling")),
                ("group", Value::str("block-weight")),
                ("subgroup", Value::str(&format!("block-weight-{region}"))),
            ])));
            let mut title_row = arr(&[(
                "#attributes",
                Value::Array(arr(&[
                    (
                        "class",
                        list(&["region-title", &format!("region-title-{region}")]),
                    ),
                    ("no_striping", Value::Bool(true)),
                ])),
            )]);
            title_row.insert(
                "title",
                Value::Array(arr(&[
                    (
                        "#theme_wrappers",
                        Value::Array(arr(&[(
                            "container",
                            Value::Array(arr(&[(
                                "#attributes",
                                Value::Array(arr(&[("class", Value::str("region-title__action"))])),
                            )])),
                        )])),
                    ),
                    ("#prefix", Value::str(title)),
                    ("#type", Value::str("link")),
                    (
                        "#title",
                        t(
                            "Place block <span class=\"visually-hidden\">in the %region region</span>",
                            &[("%region", Value::str(title))],
                        ),
                    ),
                    (
                        "#url",
                        route_url(
                            "block.admin_library",
                            arr(&[("theme", Value::str(&self.theme))]),
                            arr(&[("region", Value::str(region))]),
                        ),
                    ),
                    (
                        "#wrapper_attributes",
                        Value::Array(arr(&[("colspan", Value::Int(5))])),
                    ),
                    (
                        "#attributes",
                        Value::Array({
                            let mut a = arr(&[("class", list(&["use-ajax", "button", "button--small"]))]);
                            if let Value::Array(d) = link_attrs_dialog() {
                                a.insert("data-dialog-type", d.get("data-dialog-type").cloned().unwrap_or(Value::Null));
                                a.insert("data-dialog-options", d.get("data-dialog-options").cloned().unwrap_or(Value::Null));
                            }
                            a
                        }),
                    ),
                ])),
            );
            table.insert(format!("region-{region}").as_str(), Value::Array(title_row));
            let in_region: Vec<&PhpArray> = self
                .blocks
                .iter()
                .filter(|b| php::str_of(b, "region") == *region)
                .collect();
            let mut message = arr(&[(
                "#attributes",
                Value::Array(arr(&[(
                    "class",
                    list(&[
                        "region-message",
                        &format!("region-{region}-message"),
                        if in_region.is_empty() {
                            "region-empty"
                        } else {
                            "region-populated"
                        },
                    ]),
                )])),
            )]);
            message.insert(
                "message",
                Value::Array(arr(&[
                    (
                        "#markup",
                        Value::str(&format!(
                            "<em>{}</em>",
                            php::to_str(&t("No blocks in this region", &[]))
                        )),
                    ),
                    (
                        "#wrapper_attributes",
                        Value::Array(arr(&[("colspan", Value::Int(5))])),
                    ),
                ])),
            );
            table.insert(
                format!("region-{region}-message").as_str(),
                Value::Array(message),
            );
            for b in in_region {
                let id = php::str_of(b, "id");
                let settings = php::arr(b, "settings");
                let label = php::str_of(&settings, "label");
                let status = php::truthy(b, "status");
                let mut classes = vec![
                    "draggable".to_owned(),
                    if status {
                        "block-enabled"
                    } else {
                        "block-disabled"
                    }
                    .to_owned(),
                ];
                if self.placement.as_deref() == Some(rupal_component::html::get_class(&id).as_str())
                {
                    classes.push("color-success".into());
                    classes.push("js-block-placed".into());
                }
                let class_refs: Vec<&str> = classes.iter().map(String::as_str).collect();
                let mut row = arr(&[(
                    "#attributes",
                    Value::Array(arr(&[("class", list(&class_refs))])),
                )]);
                let mut info = arr(&[(
                    "#wrapper_attributes",
                    Value::Array(arr(&[("class", list(&["block"]))])),
                )]);
                if status {
                    info.insert("#plain_text", Value::str(&label));
                } else {
                    info.insert(
                        "#markup",
                        t("@label (disabled)", &[("@label", Value::str(&label))]),
                    );
                }
                row.insert("info", Value::Array(info));
                let plugin = php::str_of(b, "plugin");
                let category = defs
                    .iter()
                    .find(|d| d.id == plugin)
                    .map(|d| d.category.clone())
                    .unwrap_or_default();
                row.insert(
                    "type",
                    Value::Array(arr(&[("#markup", Value::str(&category))])),
                );
                let mut region_theme = PhpArray::new();
                region_theme.insert(
                    "region",
                    Value::Array(arr(&[
                        ("#type", Value::str("select")),
                        ("#default_value", Value::str(region)),
                        ("#required", Value::Bool(true)),
                        (
                            "#title",
                            t("Region for @block block", &[("@block", Value::str(&label))]),
                        ),
                        ("#title_display", Value::str("invisible")),
                        ("#options", Value::Array(region_options.clone())),
                        (
                            "#attributes",
                            Value::Array(arr(&[(
                                "class",
                                list(&["block-region-select", &format!("block-region-{region}")]),
                            )])),
                        ),
                        ("#parents", list(&["blocks", &id, "region"])),
                    ])),
                );
                region_theme.insert(
                    "theme",
                    Value::Array(arr(&[
                        ("#type", Value::str("hidden")),
                        ("#value", Value::str(&self.theme)),
                        ("#parents", list(&["blocks", &id, "theme"])),
                    ])),
                );
                row.insert("region-theme", Value::Array(region_theme));
                row.insert(
                    "weight",
                    Value::Array(arr(&[
                        ("#type", Value::str("weight")),
                        (
                            "#default_value",
                            b.get("weight").cloned().unwrap_or(Value::Int(0)),
                        ),
                        ("#delta", Value::Int(delta)),
                        (
                            "#title",
                            t("Weight for @block block", &[("@block", Value::str(&label))]),
                        ),
                        ("#title_display", Value::str("invisible")),
                        (
                            "#attributes",
                            Value::Array(arr(&[(
                                "class",
                                list(&["block-weight", &format!("block-weight-{region}")]),
                            )])),
                        ),
                    ])),
                );
                let token = self
                    .tokens
                    .iter()
                    .find(|(i, _)| *i == id)
                    .map(|(_, t)| t.as_str())
                    .unwrap_or("");
                row.insert(
                    "operations",
                    block_operations(
                        &id,
                        &label,
                        status,
                        &self.destination,
                        token,
                        &self.path_prefix,
                    ),
                );
                table.insert(id.as_str(), Value::Array(row));
            }
        }
        table
    }
}

/// `BlockListController::listing()` (`block.admin_display`,
/// `block.admin_display_theme`).
#[plugin(Controller, id = "Drupal\\block\\Controller\\BlockListController.listing", definition = ControllerDefinition {
    callable: Cow::Borrowed("Drupal\\block\\Controller\\BlockListController::listing"),
})]
#[derive(Debug)]
pub struct BlockListController;

impl CreatePlugin<Controller> for BlockListController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

fn needs_request() -> PageError {
    PageError::NotImplemented("block admin pages need the request".into())
}

impl HtmlController for BlockListController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(needs_request())
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let default_theme = ctx
                .config
                .string("system.theme", &["default"])
                .unwrap_or_else(|| ctx.theme.clone());
            let theme = ctx
                .request
                .raw_parameter("theme")
                .map_or(default_theme, str::to_owned);
            let blocks = theme_blocks(ctx, &theme);
            let mut tokens = Vec::new();
            for b in &blocks {
                let id = php::str_of(b, "id");
                let op = if php::truthy(b, "status") {
                    "disable"
                } else {
                    "enable"
                };
                let token =
                    csrf(request, &format!("admin/structure/block/manage/{id}/{op}")).await?;
                tokens.push((id, token));
            }
            // `block-placement` is removed from the request before the
            // destination is built.
            // `<current>` with the URL language's prefix.
            let language = &ctx.request.language;
            let mut destination = language.path_in_language(&ctx.request.path, &language.url);
            let rest: Vec<(String, String)> = ctx
                .request
                .query
                .iter()
                .filter(|(k, _)| k != "block-placement")
                .cloned()
                .collect();
            if !rest.is_empty() {
                let mut q = PhpArray::new();
                for (k, v) in &rest {
                    q.insert(k.as_str(), Value::str(v));
                }
                destination = format!(
                    "{destination}?{}",
                    rupal_component::url_helper::build_query(&q)
                );
            }
            let form = BlockListForm {
                regions: visible_regions(ctx, &theme),
                theme,
                blocks,
                tokens,
                destination,
                path_prefix: ctx.request.language.path_prefix.clone(),
                placement: ctx
                    .request
                    .query
                    .iter()
                    .find(|(k, _)| k == "block-placement")
                    .map(|(_, v)| v.clone()),
                services: request.services.clone(),
            };
            let fctx = rupal_page::form::form_context(ctx, request);
            run_form(&form, fctx).await
        })
    }
}

// ---------------------------------------------------------------------
// BlockLibraryController.

/// `BlockLibraryController::listBlocks()` (`block.admin_library`).
#[plugin(Controller, id = "Drupal\\block\\Controller\\BlockLibraryController.listBlocks", definition = ControllerDefinition {
    callable: Cow::Borrowed("Drupal\\block\\Controller\\BlockLibraryController::listBlocks"),
})]
#[derive(Debug)]
pub struct BlockLibraryController;

impl CreatePlugin<Controller> for BlockLibraryController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

/// `getFilteredDefinitions('block_ui', ...)` + `getSortedDefinitions()` of
/// the reference site: without `_block_ui_hidden` plugins (navigation,
/// inline blocks of layout_builder, `broken`), sorted by category and admin
/// label (`strnatcasecmp`). Only plugins of enabled modules (`modules`;
/// `core` is always there).
pub fn library_definitions(modules: &[String]) -> Vec<PluginInfo> {
    library_definitions_with(modules, Vec::new())
}

/// [`library_definitions`] with more definitions (content blocks).
pub fn library_definitions_with(modules: &[String], extra: Vec<PluginInfo>) -> Vec<PluginInfo> {
    let mut defs: Vec<PluginInfo> = plugin_definitions()
        .into_iter()
        .chain(extra)
        .filter(|d| {
            !(d.id.starts_with("navigation_")
                || d.id.starts_with("inline_block:")
                || d.id == "broken")
                && (d.provider == "core" || modules.contains(&d.provider))
        })
        .collect();
    defs.sort_by(|a, b| {
        a.category
            .to_lowercase()
            .cmp(&b.category.to_lowercase())
            .then_with(|| {
                a.admin_label
                    .to_lowercase()
                    .cmp(&b.admin_label.to_lowercase())
            })
    });
    defs
}

impl HtmlController for BlockLibraryController {
    fn main_content(&self, ctx: &PageContext) -> Result<MainContent, PageError> {
        library(ctx, Vec::new())
    }

    /// The content block derivatives come from the database.
    fn main_content_async<'a>(
        &'a self,
        ctx: &'a PageContext,
        conn: &'a rupal_database::Connection,
    ) -> rupal_page::controller::MainContentFuture<'a> {
        Box::pin(async move {
            let extra = content_block_definitions(conn, &ctx.modules)
                .await
                .map_err(setup)?;
            library(ctx, extra)
        })
    }
}

/// `BlockLibraryController::listBlocks()` with the content block
/// derivatives `extra`.
fn library(ctx: &PageContext, extra: Vec<PluginInfo>) -> Result<MainContent, PageError> {
    let theme = ctx.request.raw_parameter("theme").unwrap_or("").to_owned();
    let query = |k: &str| {
        ctx.request
            .query
            .iter()
            .find(|(n, _)| n == k)
            .map(|(_, v)| v.clone())
    };
    let region = query("region");
    let weight = query("weight");
    let mut rows = PhpArray::new();
    for d in library_definitions_with(&ctx.modules, extra) {
        let mut row = PhpArray::new();
        row.insert(
            "title",
            Value::Array(arr(&[(
                "data",
                // The inline template `<div class="block-filter-text-source">{{ label }}</div>`
                // (rupal-page renders no inline templates: the escaped markup).
                Value::Array(arr(&[(
                    "#markup",
                    Value::str(&format!(
                        "<div class=\"block-filter-text-source\">{}</div>",
                        rupal_component::html::escape(&d.admin_label)
                    )),
                )])),
            )])),
        );
        row.insert(
            "category",
            Value::Array(arr(&[("data", Value::str(&d.category))])),
        );
        let mut q = PhpArray::new();
        if let Some(r) = region.as_deref().filter(|r| !r.is_empty()) {
            q.insert("region", Value::str(r));
        }
        if let Some(w) = &weight {
            q.insert("weight", Value::str(w));
        }
        let mut add = arr(&[
            ("title", t("Place block", &[])),
            (
                "url",
                route_url(
                    "block.admin_add",
                    arr(&[
                        ("plugin_id", Value::str(&d.id)),
                        ("theme", Value::str(&theme)),
                    ]),
                    PhpArray::new(),
                ),
            ),
            (
                "attributes",
                Value::Array(arr(&[
                    ("class", list(&["use-ajax"])),
                    ("data-dialog-type", Value::str("modal")),
                    (
                        "data-dialog-options",
                        Value::str(&rupal_page::json::encode(&Value::Array(arr(&[(
                            "width",
                            Value::Int(970),
                        )])))),
                    ),
                ])),
            ),
        ]);
        if !q.is_empty() {
            add.insert("query", Value::Array(q));
        }
        let mut ops = arr(&[
            ("#type", Value::str("operations")),
            ("#links", Value::Array(arr(&[("add", Value::Array(add))]))),
        ]);
        rupal_form::admin_elements::with_element_info(&mut ops, "operations", &ctx.theme);
        row.insert(
            "operations",
            Value::Array(arr(&[("data", Value::Array(ops))])),
        );
        rows.push(Value::Array(row));
    }
    let mut build = PhpArray::new();
    php::push(
        php::arr_mut(&mut build, "#attached"),
        "library",
        Value::str("block/drupal.block.admin"),
    );
    // Modals render no other part of the page: the local actions are
    // part of the listing.
    if query("_wrapper_format").as_deref() == Some("drupal_modal")
        && let Some(menu) = ctx.menu.as_ref()
    {
        // BlockContentAddLocalAction::getOptions(): the theme of the route
        // and the region of the request in the query.
        let mut actions = menu.local_actions_for(&ctx.request.route, "", &ctx.request.query)?;
        if !actions.is_empty() {
            actions.insert("#prefix", Value::str("<ul class=\"action-links\">"));
            actions.insert("#suffix", Value::str("</ul>"));
        }
        build.insert("local_actions", Value::Array(actions));
    }
    // Search::preRenderSearch() without the form builder (no id, name).
    let placeholder = t("Filter by block name", &[]);
    build.insert(
        "filter",
        Value::Array(arr(&[
            ("#type", Value::str("search")),
            ("#theme", Value::str("input__search")),
            ("#theme_wrappers", list(&["form_element"])),
            ("#title", t("Filter", &[])),
            ("#title_display", Value::str("invisible")),
            ("#size", Value::Int(30)),
            ("#maxlength", Value::Int(128)),
            ("#placeholder", placeholder.clone()),
            ("#input", Value::Bool(true)),
            ("#defaults_loaded", Value::Bool(true)),
            (
                "#attributes",
                Value::Array(arr(&[
                    ("class", list(&["block-filter-text", "form-search"])),
                    ("data-element", Value::str(".block-add-table")),
                    (
                        "title",
                        t("Enter a part of the block name to filter by.", &[]),
                    ),
                    ("type", Value::str("search")),
                    ("size", Value::Int(30)),
                    ("maxlength", Value::Int(128)),
                    ("placeholder", placeholder),
                ])),
            ),
        ])),
    );
    let mut header = PhpArray::new();
    for h in ["Block", "Category", "Operations"] {
        header.push(Value::Array(arr(&[("data", t(h, &[]))])));
    }
    let mut table = arr(&[
        ("#type", Value::str("table")),
        ("#header", Value::Array(header)),
        ("#rows", Value::Array(rows)),
        ("#empty", t("No blocks available.", &[])),
        (
            "#attributes",
            Value::Array(arr(&[("class", list(&["block-add-table"]))])),
        ),
    ]);
    rupal_form::admin_elements::with_element_info(&mut table, "table", &ctx.theme);
    build.insert("blocks", Value::Array(table));
    Ok(MainContent {
        element: rupal_render::Element::from_php(&build)?,
        title: None,
        parameters: Vec::new(),
    })
}

// ---------------------------------------------------------------------
// BlockController::performOperation().

/// `BlockController::performOperation()` (`entity.block.enable`,
/// `entity.block.disable`).
#[plugin(Controller, id = "Drupal\\block\\Controller\\BlockController.performOperation", definition = ControllerDefinition {
    callable: Cow::Borrowed("Drupal\\block\\Controller\\BlockController::performOperation"),
})]
#[derive(Debug)]
pub struct BlockOperationController;

impl CreatePlugin<Controller> for BlockOperationController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for BlockOperationController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(needs_request())
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let id = ctx
                .request
                .raw_parameter("block")
                .ok_or_else(|| setup("no block parameter"))?;
            let op = ctx.request.route_default("op").unwrap_or("");
            let mut data = ctx
                .config
                .get(&format!("block.block.{id}"))
                .cloned()
                .ok_or_else(|| setup(format!("block {id} vanished")))?;
            data.insert("status", Value::Bool(op == "enable"));
            save_block(&request.services, &data, false)
                .await
                .map_err(setup)?;
            let messenger = rupal_form::SessionMessenger(Arc::clone(&request.services.session));
            rupal_form::Messenger::add_message(
                &messenger,
                t("The block settings have been updated.", &[]),
                "status",
            );
            // ControllerBase::redirect('block.admin_display'); the
            // `destination` query replaces it (RedirectResponseSubscriber).
            let host = rupal_page::form::http_host(ctx);
            let target = request
                .query
                .get("destination")
                .map(php::to_str)
                .filter(|d| d.starts_with('/'))
                .unwrap_or_else(|| "/admin/structure/block".into());
            Ok(ControllerResponse::Redirect {
                status: 302,
                location: format!("http://{host}{target}"),
            })
        })
    }
}

// ---------------------------------------------------------------------
// BlockForm.

/// `BlockForm` (`block_form`): place a block (`BlockAddController`) or
/// configure one (`entity.block.edit_form`).
#[derive(Clone)]
pub struct BlockForm {
    /// The block config data (empty `id` for a new block).
    pub entity: PhpArray,
    /// New block.
    pub is_new: bool,
    /// The plugin.
    pub plugin: PluginInfo,
    /// Visible regions of the block's theme.
    pub regions: Vec<(String, String)>,
    /// Existing block IDs (machine name `exists`).
    pub existing: Vec<String>,
    /// The labels of the visibility condition forms.
    pub visibility: crate::visibility::VisibilityFacts,
    /// The services.
    pub services: RequestServices,
}

impl std::fmt::Debug for BlockForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("BlockForm")
    }
}

impl BlockForm {
    fn theme(&self) -> String {
        php::str_of(&self.entity, "theme")
    }

    /// `BlockRepository::getUniqueMachineName()` of the plugin's
    /// `getMachineNameSuggestion()` (transliterated admin label, only
    /// `[a-z0-9_]`).
    fn unique_machine_name(&self) -> String {
        let suggestion: String = self
            .plugin
            .admin_label
            .to_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect::<String>()
            .replace('_', "");
        let base = format!("{}_{suggestion}", self.theme());
        if !self.existing.contains(&base) {
            return base;
        }
        let mut count = 1;
        loop {
            let candidate = format!("{base}_{count}");
            if !self.existing.contains(&candidate) {
                return candidate;
            }
            count += 1;
        }
    }
}

#[async_trait]
impl FormInterface for BlockForm {
    fn form_id(&self) -> String {
        "block_form".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        set(&mut form, "#tree", Value::Bool(true));
        let settings = php::arr(&self.entity, "settings");
        // BlockPluginTrait::buildConfigurationForm().
        let mut s = PhpArray::new();
        s.insert(
            "provider",
            Value::Array(arr(&[
                ("#type", Value::str("value")),
                ("#value", Value::str(&self.plugin.provider)),
            ])),
        );
        s.insert(
            "admin_label",
            Value::Array(arr(&[
                ("#type", Value::str("item")),
                ("#title", t("Block description", &[])),
                ("#plain_text", Value::str(&self.plugin.admin_label)),
            ])),
        );
        let label = php::get(&settings, "label")
            .map(php::to_str)
            .unwrap_or_else(|| self.plugin.admin_label.clone());
        s.insert(
            "label",
            Value::Array(arr(&[
                ("#type", Value::str("textfield")),
                ("#title", t("Title", &[])),
                ("#maxlength", Value::Int(255)),
                ("#default_value", Value::str(&label)),
                ("#required", Value::Bool(true)),
            ])),
        );
        let display = php::get(&settings, "label_display")
            .map(php::to_str)
            .unwrap_or_else(|| {
                // defaultConfiguration(): SystemPoweredByBlock hides its label.
                if self.plugin.id == "system_powered_by_block" {
                    "0".into()
                } else {
                    "visible".into()
                }
            });
        s.insert(
            "label_display",
            Value::Array(arr(&[
                ("#type", Value::str("checkbox")),
                ("#title", t("Display title", &[])),
                ("#default_value", Value::Bool(display == "visible")),
                ("#return_value", Value::str("visible")),
            ])),
        );
        set(&mut form, "settings", Value::Array(s));
        set(
            &mut form,
            "visibility",
            Value::Array(crate::visibility::build(
                &php::arr(&self.entity, "visibility"),
                &self.visibility,
            )),
        );
        let id_default = if self.is_new {
            self.unique_machine_name()
        } else {
            php::str_of(&self.entity, "id")
        };
        set(
            &mut form,
            "id",
            Value::Array(arr(&[
                ("#type", Value::str("machine_name")),
                ("#maxlength", Value::Int(64)),
                (
                    "#description",
                    t(
                        "A unique name for this block instance. Must be alpha-numeric and underscore separated.",
                        &[],
                    ),
                ),
                ("#default_value", Value::str(&id_default)),
                (
                    "#machine_name",
                    Value::Array(arr(&[
                        ("exists", Value::str("\\Drupal\\block\\Entity\\Block::load")),
                        ("replace_pattern", Value::str("[^a-z0-9_.]|(^\\.)")),
                        ("source", list(&["settings", "label"])),
                        (
                            "error",
                            t(
                                "The machine-readable name must contain only lowercase letters, numbers, underscores and periods, and must not begin with a period.",
                                &[],
                            ),
                        ),
                    ])),
                ),
                ("#required", Value::Bool(true)),
                ("#disabled", Value::Bool(!self.is_new)),
            ])),
        );
        set(
            &mut form,
            "theme",
            Value::Array(arr(&[
                ("#type", Value::str("value")),
                ("#value", Value::str(&self.theme())),
            ])),
        );
        let weight = if self.is_new {
            ctx.request
                .query
                .get("weight")
                .map(|w| php::to_str(w).parse::<i64>().unwrap_or(0))
                .unwrap_or(0)
        } else {
            self.entity
                .get("weight")
                .and_then(Value::as_int)
                .unwrap_or(0)
        };
        set(
            &mut form,
            "weight",
            Value::Array(arr(&[
                ("#type", Value::str("hidden")),
                ("#default_value", Value::Int(weight)),
            ])),
        );
        let region = if self.is_new {
            ctx.request
                .query
                .get("region")
                .map(php::to_str)
                .unwrap_or_else(|| php::str_of(&self.entity, "region"))
        } else {
            php::str_of(&self.entity, "region")
        };
        let mut options = PhpArray::new();
        for (r, l) in &self.regions {
            options.insert(r.as_str(), Value::str(l));
        }
        set(
            &mut form,
            "region",
            Value::Array(arr(&[
                ("#type", Value::str("select")),
                ("#title", t("Region", &[])),
                (
                    "#description",
                    t(
                        "Select the region where this block should be displayed.",
                        &[],
                    ),
                ),
                ("#default_value", Value::str(&region)),
                ("#required", Value::Bool(true)),
                ("#options", Value::Array(options)),
                (
                    "#prefix",
                    Value::str("<div id=\"edit-block-region-wrapper\">"),
                ),
                ("#suffix", Value::str("</div>")),
            ])),
        );
        php::push(
            php::arr_mut(&mut form, "#attached"),
            "library",
            Value::str("block/drupal.block.admin"),
        );
        // EntityForm::actions() with BlockForm's labels.
        let mut actions = arr(&[("#type", Value::str("actions"))]);
        actions.insert(
            "submit",
            Value::Array(arr(&[
                ("#type", Value::str("submit")),
                ("#value", t("Save block", &[])),
                ("#submit", list(&["::submitForm", "::save"])),
                ("#button_type", Value::str("primary")),
            ])),
        );
        if !self.is_new {
            actions.insert(
                "delete",
                Value::Array(arr(&[
                    ("#type", Value::str("link")),
                    ("#title", t("Remove block", &[])),
                    ("#access", Value::Bool(true)),
                    // EntityForm::actions() (dialog) and default_admin's
                    // Helper::convertLinkToActionLink(trash, danger).
                    (
                        "#attributes",
                        Value::Array(arr(&[
                            (
                                "class",
                                list(&[
                                    "use-ajax",
                                    "action-link",
                                    "action-link--danger",
                                    "action-link--icon-trash",
                                ]),
                            ),
                            ("data-dialog-type", Value::str("modal")),
                            (
                                "data-dialog-options",
                                Value::str(&rupal_page::json::encode(&Value::Array(arr(&[(
                                    "width",
                                    Value::Int(880),
                                )])))),
                            ),
                        ])),
                    ),
                    (
                        "#attached",
                        Value::Array(arr(&[(
                            "library",
                            list(&[rupal_template::library_map::core::DRUPAL_DIALOG_AJAX]),
                        )])),
                    ),
                    (
                        "#url",
                        route_url(
                            "entity.block.delete_form",
                            arr(&[("block", Value::str(&php::str_of(&self.entity, "id")))]),
                            PhpArray::new(),
                        ),
                    ),
                ])),
            );
        }
        set(&mut form, "actions", Value::Array(actions));
        php::push(
            php::arr_mut(&mut form, "#attributes"),
            "class",
            Value::str("block-form"),
        );
        Ok(form)
    }

    async fn validate_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        if self.is_new {
            let id = state.get_value("id").map(php::to_str).unwrap_or_default();
            if self.existing.contains(&id) {
                state.set_error_by_name(
                    "id",
                    t(
                        "The machine-readable name is already in use. It must be unique.",
                        &[],
                    ),
                )?;
            }
        }
        Ok(())
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        Ok(())
    }

    async fn call_method(
        &self,
        name: &str,
        form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        match name {
            "submitForm" => self.submit_form(form, state, ctx).await,
            "validateForm" => self.validate_form(form, state, ctx).await,
            "save" => self.save(state, ctx).await,
            other => Err(rupal_form::FormError::UnknownCallback(format!("::{other}"))),
        }
    }
}

impl BlockForm {
    async fn save(&self, state: &mut FormState, ctx: &FormContext) -> rupal_form::Result<()> {
        let settings = match state.get_value("settings") {
            Some(Value::Array(a)) => a.clone(),
            _ => PhpArray::new(),
        };
        let label = php::str_of(&settings, "label");
        let display = match settings.get("label_display") {
            Some(v) if !rupal_render::markup::php_empty(v) => php::to_str(v),
            _ => "0".into(),
        };
        let region = state
            .get_value("region")
            .map(php::to_str)
            .unwrap_or_default();
        let weight = state
            .get_value("weight")
            .map(|w| php::to_str(w).parse::<i64>().unwrap_or(0))
            .unwrap_or(0);
        let theme = self.theme();
        let (uuid, id, status) = if self.is_new {
            (
                rupal_component::uuid::generate(),
                state.get_value("id").map(php::to_str).unwrap_or_default(),
                true,
            )
        } else {
            (
                php::str_of(&self.entity, "uuid"),
                php::str_of(&self.entity, "id"),
                php::truthy(&self.entity, "status"),
            )
        };
        let mut data = block_config(
            &BlockValues {
                uuid: &uuid,
                id: &id,
                theme: &theme,
                region: &region,
                weight,
                label: &label,
                label_display: &display,
                status,
            },
            &self.plugin,
        );
        // submitVisibility() and calculateDependencies() of the conditions.
        let (visibility, condition_modules, condition_config) = crate::visibility::submit(
            &match state.get_value("visibility") {
                Some(Value::Array(a)) => a.clone(),
                _ => PhpArray::new(),
            },
            &php::arr(&self.entity, "visibility"),
            &self.visibility,
        );
        data.insert("visibility", Value::Array(visibility.clone()));
        let mut modules = vec![self.plugin.provider.clone()];
        modules.extend(condition_modules);
        modules.sort();
        modules.dedup();
        let mut config = condition_config;
        config.sort();
        config.dedup();
        let mut deps = PhpArray::new();
        if !config.is_empty() {
            deps.insert("config", list(&config));
        }
        if !self.plugin.content_dependencies.is_empty() {
            let c: Vec<&str> = self
                .plugin
                .content_dependencies
                .iter()
                .map(String::as_str)
                .collect();
            deps.insert("content", list(&c));
        }
        deps.insert("module", list(&modules));
        deps.insert("theme", list(&[theme.as_str()]));
        data.insert("dependencies", Value::Array(deps.clone()));
        if !self.is_new {
            // Keep stored keys that the form does not edit (`_core`) in
            // their place.
            let mut kept = self.entity.clone();
            kept.insert("dependencies", Value::Array(deps));
            kept.insert("visibility", Value::Array(visibility));
            for k in ["region", "weight", "settings"] {
                if let Some(v) = data.get(k) {
                    kept.insert(k, v.clone());
                }
            }
            if let (Some(Value::Array(old)), Some(Value::Array(new))) =
                (self.entity.get("settings"), data.get("settings"))
            {
                let mut s = old.clone();
                for (k, v) in new.iter() {
                    s.insert(k.clone(), v.clone());
                }
                kept.insert("settings", Value::Array(s));
            }
            data = kept;
        }
        save_block(&self.services, &data, self.is_new)
            .await
            .map_err(form_err)?;
        ctx.messenger
            .add_message(t("The block configuration has been saved.", &[]), "status");
        let mut options = PhpArray::new();
        options.insert(
            "query",
            Value::Array(arr(&[(
                "block-placement",
                Value::str(&rupal_component::html::get_class(&id)),
            )])),
        );
        state.redirect = Some(Url::from_route(
            "block.admin_display_theme",
            arr(&[("theme", Value::str(&theme))]),
            options,
        ));
        Ok(())
    }
}

fn existing_ids(ctx: &PageContext) -> Vec<String> {
    ctx.config
        .with_prefix("block.block.")
        .map(|(n, _)| n.trim_start_matches("block.block.").to_owned())
        .collect()
}

/// `BlockAddController::blockAddConfigureForm()` (`block.admin_add`).
#[plugin(Controller, id = "Drupal\\block\\Controller\\BlockAddController.blockAddConfigureForm", definition = ControllerDefinition {
    callable: Cow::Borrowed("Drupal\\block\\Controller\\BlockAddController::blockAddConfigureForm"),
})]
#[derive(Debug)]
pub struct BlockAddController;

impl CreatePlugin<Controller> for BlockAddController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for BlockAddController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(needs_request())
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let plugin_id = ctx
                .request
                .raw_parameter("plugin_id")
                .ok_or_else(|| setup("no plugin_id"))?;
            let plugin = plugin_info_async(&request.services.conn, &ctx.modules, plugin_id)
                .await?
                .ok_or_else(|| PageError::NotImplemented(format!("block plugin {plugin_id}")))?;
            let theme = match ctx.request.raw_parameter("theme") {
                Some(t) if !t.is_empty() => t.to_owned(),
                _ => ctx
                    .config
                    .string("system.theme", &["default"])
                    .unwrap_or_else(|| ctx.theme.clone()),
            };
            let region = request
                .query
                .get("region")
                .map(php::to_str)
                .unwrap_or_default();
            let entity = arr(&[
                ("plugin", Value::str(&plugin.id)),
                ("theme", Value::str(&theme)),
                ("region", Value::str(&region)),
            ]);
            let form = BlockForm {
                entity,
                is_new: true,
                regions: visible_regions(ctx, &theme),
                plugin,
                existing: existing_ids(ctx),
                visibility: crate::visibility::VisibilityFacts {
                    languages: crate::visibility::language_facts(ctx),
                    ..crate::visibility::VisibilityFacts::load(
                        &request.services.conn,
                        ctx.modules.iter().any(|m| m == "taxonomy"),
                    )
                    .await
                    .map_err(setup)?
                },
                services: request.services.clone(),
            };
            let mut fctx = rupal_page::form::form_context(ctx, request);
            // `Block::load` as the machine name's `exists` callback (a
            // machine name other than the suggested one is checked).
            let existing = form.existing.clone();
            let mut callbacks = (*fctx.callbacks).clone();
            callbacks.exists("\\Drupal\\block\\Entity\\Block::load", move |v| {
                existing.iter().any(|e| e == v)
            });
            fctx.callbacks = Arc::new(callbacks);
            run_form(&form, fctx).await
        })
    }
}

/// `entity_form.block.default` (`entity.block.edit_form`).
#[plugin(Controller, id = "entity_form.block.default", definition = ControllerDefinition {
    callable: Cow::Borrowed("entity_form.block.default"),
})]
#[derive(Debug)]
pub struct BlockEditController;

impl CreatePlugin<Controller> for BlockEditController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

fn load_block(ctx: &PageContext) -> Result<PhpArray, PageError> {
    let id = ctx
        .request
        .raw_parameter("block")
        .ok_or_else(|| setup("no block parameter"))?;
    ctx.config
        .get(&format!("block.block.{id}"))
        .cloned()
        .ok_or_else(|| setup(format!("block {id} vanished")))
}

impl HtmlController for BlockEditController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(needs_request())
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let entity = load_block(ctx)?;
            let plugin_id = php::str_of(&entity, "plugin");
            let plugin = plugin_info_async(&request.services.conn, &ctx.modules, &plugin_id)
                .await?
                .ok_or_else(|| PageError::NotImplemented(format!("block plugin {plugin_id}")))?;
            let theme = php::str_of(&entity, "theme");
            let form = BlockForm {
                entity,
                is_new: false,
                regions: visible_regions(ctx, &theme),
                plugin,
                existing: existing_ids(ctx),
                visibility: crate::visibility::VisibilityFacts {
                    languages: crate::visibility::language_facts(ctx),
                    ..crate::visibility::VisibilityFacts::load(
                        &request.services.conn,
                        ctx.modules.iter().any(|m| m == "taxonomy"),
                    )
                    .await
                    .map_err(setup)?
                },
                services: request.services.clone(),
            };
            let fctx = rupal_page::form::form_context(ctx, request);
            run_form(&form, fctx).await
        })
    }
}

// ---------------------------------------------------------------------
// BlockDeleteForm.

/// `BlockDeleteForm` (`block_delete_form`).
#[derive(Clone)]
pub struct BlockDeleteForm {
    entity: PhpArray,
    services: RequestServices,
    log: rupal_page::config_entity::LogContext,
}

impl std::fmt::Debug for BlockDeleteForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("BlockDeleteForm")
    }
}

#[async_trait]
impl FormInterface for BlockDeleteForm {
    fn form_id(&self) -> String {
        "block_delete_form".into()
    }

    fn base_form_id(&self) -> Option<String> {
        Some("block_confirm_form".into())
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let label = php::str_of(&php::arr(&self.entity, "settings"), "label");
        set(
            &mut form,
            "#title",
            t(
                "Remove the @label block from the @region region?",
                &[
                    ("@label", Value::str(&label)),
                    ("@region", Value::str(&php::str_of(&self.entity, "region"))),
                ],
            ),
        );
        php::push(
            php::arr_mut(&mut form, "#attributes"),
            "class",
            Value::str("confirmation"),
        );
        let theme = php::str_of(&self.entity, "theme");
        let mut generator_url = PhpArray::new();
        generator_url.insert("theme", Value::str(&theme));
        set(
            &mut form,
            "description",
            Value::Array(arr(&[(
                "#markup",
                t(
                    "This will remove the block placement. You will need to <a href=\":url\">place it again</a> in order to undo this action.",
                    &[(
                        ":url",
                        Value::str(&format!("/admin/structure/block/list/{theme}")),
                    )],
                ),
            )])),
        );
        set(
            &mut form,
            "confirm",
            Value::Array(arr(&[
                ("#type", Value::str("hidden")),
                ("#value", Value::Int(1)),
            ])),
        );
        if !php::isset(&form, "#theme") {
            set(&mut form, "#theme", Value::str("confirm_form"));
        }
        let mut actions = PhpArray::new();
        actions.insert(
            "submit",
            Value::Array(arr(&[
                ("#type", Value::str("submit")),
                ("#value", t("Remove", &[])),
                ("#submit", list(&["::submitForm"])),
                ("#button_type", Value::str("primary")),
                (
                    "#attributes",
                    Value::Array(arr(&[("class", list(&["button--danger"]))])),
                ),
            ])),
        );
        actions.insert(
            "cancel",
            Value::Array(arr(&[
                ("#type", Value::str("link")),
                ("#title", t("Cancel", &[])),
                (
                    "#attributes",
                    Value::Array(arr(&[(
                        "class",
                        list(&["button", "dialog-cancel", "button--secondary"]),
                    )])),
                ),
                (
                    "#url",
                    route_url("block.admin_display", PhpArray::new(), PhpArray::new()),
                ),
                (
                    "#cache",
                    Value::Array(arr(&[("contexts", list(&["url.query_args:destination"]))])),
                ),
            ])),
        );
        actions.insert("#type", Value::str("actions"));
        set(&mut form, "actions", Value::Array(actions));
        Ok(form)
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let id = php::str_of(&self.entity, "id");
        let name = format!("block.block.{id}");
        rupal_config::DatabaseStorage::cached(&self.services.conn)
            .delete("", &name)
            .await
            .map_err(form_err)?;
        rupal_cache::invalidate_tags_now(
            &self.services.conn,
            &[format!("config:{name}"), "config:block_list".to_owned()],
        )
        .await
        .map_err(form_err)?;
        let label = php::str_of(&php::arr(&self.entity, "settings"), "label");
        ctx.messenger.add_message(
            t(
                "The block %name has been removed from the %region region.",
                &[
                    ("%name", Value::str(&label)),
                    ("%region", Value::str(&php::str_of(&self.entity, "region"))),
                ],
            ),
            "status",
        );
        // EntityDeleteFormTrait::logDeletionMessage(): the provider's
        // channel, `info`, the singular label as a TranslatableMarkup.
        self.log
            .log_values(
                &self.services.conn,
                rupal_logger::RfcLogLevel::Info,
                "block",
                "The @entity-type %label has been deleted.",
                &[
                    (
                        "@entity-type".to_owned(),
                        rupal_logger::LogValue::Translatable("block".into()),
                    ),
                    ("%label".to_owned(), rupal_logger::LogValue::Str(label)),
                ],
                "",
            )
            .await;
        state.set_redirect("block.admin_display", PhpArray::new());
        Ok(())
    }
}

/// `entity_form.block.delete` (`entity.block.delete_form`).
#[plugin(Controller, id = "entity_form.block.delete", definition = ControllerDefinition {
    callable: Cow::Borrowed("entity_form.block.delete"),
})]
#[derive(Debug)]
pub struct BlockDeleteController;

impl CreatePlugin<Controller> for BlockDeleteController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for BlockDeleteController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(needs_request())
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let form = BlockDeleteForm {
                entity: load_block(ctx)?,
                services: request.services.clone(),
                log: rupal_page::config_entity::LogContext::of(ctx, request),
            };
            let fctx = rupal_page::form::form_context(ctx, request);
            run_form(&form, fctx).await
        })
    }
}
