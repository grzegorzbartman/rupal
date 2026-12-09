//! `AdminController::index()` (`system.admin_index`, `/admin/index`): for each enabled module (sorted by name) with admin tasks,
//! its admin menu links sorted by title and "Configure <module>
//! permissions" last. PHP prints the `system_admin_index` theme hook; Rupal
//! builds the same cards as the admin overview pages (`admin_page` of
//! `admin_block`s with `admin_block_content`), the template of `/admin/config`.

use rupal_page::admin_list::{self, arr, natural_case_cmp};
use rupal_page::controller::ControllerResponse;
use rupal_page::{PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};
use rupal_routing::Url;

/// One module's section: its name, description and links (title, description, URL).
pub type Section = (String, String, Vec<(String, String, Url)>);

/// The sections of the page.
///
/// # Errors
///
/// A menu error.
pub fn sections(ctx: &PageContext) -> Result<Vec<Section>, PageError> {
    let mut modules: Vec<(String, String, String)> = ctx
        .modules
        .iter()
        .filter_map(|m| {
            let ext = rupal_extension::find(m)?;
            Some((
                m.clone(),
                ext.info_str("name").unwrap_or(m).to_owned(),
                ext.info_str("description").unwrap_or_default().to_owned(),
            ))
        })
        .collect();
    // ModuleExtensionList::sortByName(): strcasecmp() of the names.
    modules.sort_by_key(|a| a.1.to_lowercase());
    let mut out = Vec::new();
    for (module, name, description) in modules {
        let mut tasks = admin_list::module_admin_links(ctx, &module)?;
        // SortArray::sortByTitleElement().
        tasks.sort_by(|a, b| natural_case_cmp(&a.0, &b.0));
        if admin_list::provides_permissions(&module)
            && ctx.account.has_permission("administer permissions")
        {
            let mut p = PhpArray::new();
            p.insert("modules", Value::str(&module));
            tasks.push((
                rupal_form::php::to_str(&rupal_form::php::t(
                    "Configure @module permissions",
                    &[("@module", Value::str(&name))],
                )),
                String::new(),
                Url::from_route("user.admin_permissions.module", p, PhpArray::new()),
            ));
        }
        if !tasks.is_empty() {
            out.push((name, description, tasks));
        }
    }
    Ok(out)
}

fn index(ctx: &PageContext) -> Result<ControllerResponse, PageError> {
    let mut blocks = PhpArray::new();
    for (i, (name, description, tasks)) in sections(ctx)?.into_iter().enumerate() {
        let mut content = PhpArray::new();
        for (j, (title, desc, url)) in tasks.into_iter().enumerate() {
            content.insert(
                i64::try_from(j).unwrap_or(0),
                Value::Array(arr(&[
                    ("title", Value::str(&title)),
                    ("description", Value::str(&desc)),
                    ("url", rupal_theme::values::url_value(&url)),
                ])),
            );
        }
        blocks.insert(
            i64::try_from(i).unwrap_or(0),
            Value::Array(arr(&[
                ("title", Value::str(&name)),
                ("description", rupal_form::php::t(&description, &[])),
                (
                    "content",
                    Value::Array(arr(&[
                        ("#theme", Value::str("admin_block_content")),
                        ("#content", Value::Array(content)),
                    ])),
                ),
            ])),
        );
    }
    let mut cache = PhpArray::new();
    cache.insert("contexts", admin_list::list(&["user.permissions"]));
    cache.insert("tags", admin_list::list(&["config:core.extension"]));
    admin_list::page(&arr(&[
        ("#theme", Value::str("admin_page")),
        ("#blocks", Value::Array(blocks)),
        ("#cache", Value::Array(cache)),
    ]))
}

rupal_page::request_controller!(
    /// `AdminController::index()`.
    AdminIndexController,
    "Drupal\\system\\Controller\\AdminController.index",
    |ctx, _request| { index(ctx) }
);
