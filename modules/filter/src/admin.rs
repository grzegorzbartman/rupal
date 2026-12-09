//! Text formats admin: `FilterFormatListBuilder`
//! (`filter.admin_overview`, `/admin/config/content/formats`: a draggable
//! list form, ID `filter_admin_overview`, that saves the weights) and
//! `FilterHooks::help()` for these routes. The add, edit, enable and disable
//! forms are in [`crate::format_form`].

use std::sync::Arc;

use async_trait::async_trait;
use rupal_form::php::t;
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_page::PageError;
use rupal_page::admin_list::{self, arr, list, text};
use rupal_php_compat::{PhpArray, Value};

/// A core filter plugin: ID, title, description.
pub const FILTERS: &[(&str, &str, &str)] = &[
    (
        "filter_align",
        "Align images",
        "Uses a <code>data-align</code> attribute on <code>&lt;img&gt;</code> tags to align images.",
    ),
    (
        "filter_autop",
        "Convert line breaks into HTML (i.e. <code>&lt;br&gt;</code> and <code>&lt;p&gt;</code>)",
        "",
    ),
    (
        "filter_caption",
        "Caption images",
        "Uses a <code>data-caption</code> attribute on <code>&lt;img&gt;</code> tags to caption images.",
    ),
    (
        "filter_html",
        "Limit allowed HTML tags and correct faulty HTML",
        "",
    ),
    ("filter_html_escape", "Display any HTML as plain text", ""),
    (
        "filter_html_image_secure",
        "Restrict images to this site",
        "Disallows usage of &lt;img&gt; tag sources that are not hosted on this site by replacing them with a placeholder image.",
    ),
    (
        "filter_htmlcorrector",
        "Correct faulty and chopped off HTML",
        "",
    ),
    (
        "filter_image_lazy_load",
        "Lazy load images",
        "Instruct browsers to lazy load images if dimensions are specified. Use in conjunction with and place after the 'Track images uploaded via a Text Editor' filter that adds image dimensions required for lazy loading. Results can be overridden by <code>&lt;img loading=&quot;eager&quot;&gt;</code>.",
    ),
    (
        "filter_null",
        "Provides a fallback for missing filters. Do not use.",
        "",
    ),
    ("filter_url", "Convert URLs into links", ""),
    (
        "editor_file_reference",
        "Track images uploaded via a Text Editor",
        "Ensures that the latest versions of images uploaded via a Text Editor are displayed, along with their dimensions.",
    ),
    (
        "entity_links",
        "Entity links",
        "Updates entity links with <code>data-entity-type</code> and <code>data-entity-uuid</code> attributes to point to the latest entity URL aliases.",
    ),
    (
        "media_embed",
        "Embed media",
        "Embeds media items using a custom tag, <code>&lt;drupal-media&gt;</code>. If used in conjunction with the 'Align/Caption' filters, make sure this filter is configured to run after them.",
    ),
];

/// The title of a filter plugin (the ID for an unknown one).
#[must_use]
pub fn filter_title(id: &str) -> &str {
    FILTERS.iter().find(|f| f.0 == id).map_or(id, |f| f.1)
}

/// `FilterFormat::getRoles()`: the labels of the roles that may use the
/// format (every role for the fallback format).
#[must_use]
pub fn format_roles(
    id: &str,
    fallback: &str,
    roles: &[(String, PhpArray)],
) -> Vec<(String, String)> {
    let permission = format!("use text format {id}");
    roles
        .iter()
        .filter(|(_, r)| {
            // `Role::hasPermission()`: an admin role has every permission.
            id == fallback
                || admin_list::truthy(r.get("is_admin"))
                || r.get("permissions")
                    .and_then(Value::as_array)
                    .is_some_and(|p| p.iter().any(|(_, v)| text(Some(v)) == permission))
        })
        .map(|(rid, r)| (rid.clone(), text(r.get("label"))))
        .collect()
}

/// `FilterFormatListBuilder` as a form (`DraggableListBuilder`).
#[derive(Debug, Clone)]
pub struct FilterFormatListForm {
    /// The formats in sort order.
    pub formats: Vec<(String, PhpArray)>,
    /// The roles.
    pub roles: Vec<(String, PhpArray)>,
    /// `filter.settings`.
    pub settings: PhpArray,
    /// The active theme.
    pub theme: String,
    /// The database.
    pub conn: Arc<rupal_database::Connection>,
}

#[async_trait]
impl FormInterface for FilterFormatListForm {
    fn form_id(&self) -> String {
        "filter_admin_overview".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let fallback = text(self.settings.get("fallback_format"));
        let mut header = PhpArray::new();
        header.insert("label", t("Name", &[]));
        header.insert("roles", t("Roles", &[]));
        header.insert("status", t("Status", &[]));
        header.insert("weight", t("Weight", &[]));
        header.insert("operations", t("Operations", &[]));
        let mut table = arr(&[
            ("#type", Value::str("table")),
            ("#header", Value::Array(header)),
            (
                "#empty",
                t(
                    "There are no @label yet.",
                    &[("@label", Value::str("text formats"))],
                ),
            ),
            (
                "#tabledrag",
                Value::Array(arr(&[(
                    "0",
                    Value::Array(arr(&[
                        ("action", Value::str("order")),
                        ("relationship", Value::str("sibling")),
                        ("group", Value::str("weight")),
                    ])),
                )])),
            ),
        ]);
        for (id, f) in &self.formats {
            let enabled = admin_list::truthy(f.get("status"));
            let weight = f.get("weight").and_then(Value::as_int).unwrap_or(0);
            let label = text(f.get("name"));
            let roles = if *id == fallback {
                let all = admin_list::truthy(self.settings.get("always_show_fallback_choice"));
                Value::Array(arr(&[
                    (
                        "#markup",
                        t(
                            if all {
                                "All roles may use this format"
                            } else {
                                "This format is shown when no other formats are available"
                            },
                            &[],
                        ),
                    ),
                    ("#prefix", Value::str("<em>")),
                    ("#suffix", Value::str("</em>")),
                ]))
            } else {
                let mut items = PhpArray::new();
                for (_, l) in format_roles(id, &fallback, &self.roles) {
                    items.push(Value::str(&l));
                }
                Value::Array(arr(&[
                    ("#theme", Value::str("item_list")),
                    ("#items", Value::Array(items)),
                    ("#empty", t("No roles may use this format", &[])),
                    (
                        "#context",
                        Value::Array(arr(&[("list_style", Value::str("comma-list"))])),
                    ),
                ]))
            };
            let mut ops = Vec::new();
            if enabled {
                ops.push((
                    "edit",
                    admin_list::operation(
                        t("Configure", &[]),
                        &admin_list::route_url(
                            "entity.filter_format.edit_form",
                            &[("filter_format", id)],
                            Some("/admin/config/content/formats"),
                        ),
                    ),
                ));
                if *id != fallback {
                    ops.push((
                        "disable",
                        admin_list::operation(
                            t("Disable", &[]),
                            &admin_list::route_url(
                                "entity.filter_format.disable",
                                &[("filter_format", id)],
                                Some("/admin/config/content/formats"),
                            ),
                        ),
                    ));
                }
            } else {
                ops.push((
                    "enable",
                    admin_list::operation(
                        t("Enable", &[]),
                        &admin_list::route_url(
                            "entity.filter_format.enable",
                            &[("filter_format", id)],
                            Some("/admin/config/content/formats"),
                        ),
                    ),
                ));
            }
            let ops = admin_list::operations_cell(ops, &self.theme)
                .as_array()
                .and_then(|c| c.get("data").cloned())
                .unwrap_or(Value::Null);
            let row = arr(&[
                (
                    "#attributes",
                    Value::Array(arr(&[("class", list(&["draggable"]))])),
                ),
                ("#weight", Value::Int(weight)),
                (
                    "label",
                    Value::Array(arr(&[("#plain_text", Value::str(&label))])),
                ),
                ("roles", roles),
                (
                    "status",
                    Value::Array(arr(&[(
                        "#markup",
                        t(if enabled { "Enabled" } else { "Disabled" }, &[]),
                    )])),
                ),
                (
                    "weight",
                    Value::Array(arr(&[
                        ("#type", Value::str("weight")),
                        (
                            "#title",
                            t("Weight for @title", &[("@title", Value::str(&label))]),
                        ),
                        ("#title_display", Value::str("invisible")),
                        ("#default_value", Value::Int(weight)),
                        (
                            "#attributes",
                            Value::Array(arr(&[("class", list(&["weight"]))])),
                        ),
                        ("#delta", Value::Int(10)),
                    ])),
                ),
                ("operations", ops),
            ]);
            table.insert(id.as_str(), Value::Array(row));
        }
        form.insert("formats", Value::Array(table));
        let mut actions = arr(&[("#type", Value::str("actions"))]);
        actions.insert(
            "submit",
            Value::Array(arr(&[
                ("#type", Value::str("submit")),
                ("#value", t("Save", &[])),
                ("#button_type", Value::str("primary")),
            ])),
        );
        form.insert("actions", Value::Array(actions));
        Ok(form)
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let values = state
            .get_value("formats")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        for (id, f) in &self.formats {
            let Some(new) = values
                .get(id.as_str())
                .and_then(Value::as_array)
                .and_then(|v| v.get("weight"))
                .map(|w| text(Some(w)).parse::<i64>().unwrap_or(0))
            else {
                continue;
            };
            if f.get("weight").and_then(Value::as_int) == Some(new) {
                continue;
            }
            let mut f = f.clone();
            f.insert("weight", Value::Int(new));
            let langcode = text(f.get("langcode"));
            rupal_page::config_entity::save(&self.conn, "filter_format", f, &langcode, false)
                .await
                .map_err(rupal_form::FormError::Database)?;
        }
        ctx.messenger
            .add_message(t("The text format ordering has been saved.", &[]), "status");
        Ok(())
    }
}

async fn formats(
    conn: &Arc<rupal_database::Connection>,
) -> Result<Vec<(String, PhpArray)>, PageError> {
    let mut formats = admin_list::config_entities(conn, "filter.format.").await?;
    admin_list::sort_config_entities(&mut formats, "name");
    Ok(formats)
}

async fn roles(
    conn: &Arc<rupal_database::Connection>,
) -> Result<Vec<(String, PhpArray)>, PageError> {
    let mut roles = admin_list::config_entities(conn, "user.role.").await?;
    admin_list::sort_config_entities(&mut roles, "label");
    Ok(roles)
}

rupal_page::request_controller!(
    /// `entity_list.filter_format` (`filter.admin_overview`).
    FilterFormatListController,
    "entity_list.filter_format",
    |ctx, request| {
        let conn = &request.services.conn;
        let form = FilterFormatListForm {
            formats: formats(conn).await?,
            roles: roles(conn).await?,
            settings: admin_list::config_object(conn, "filter.settings").await?.unwrap_or_default(),
            theme: ctx.theme.clone(),
            conn: Arc::clone(conn),
        };
        admin_list::form(&form, ctx, request).await
    }
);

/// `FilterHooks::help()` (`help.page.filter`
/// revision 5, `crate::help::page()`).
#[rupal_hook::hook(rupal_page::help::Help)]
pub fn help(args: &mut rupal_page::help::HelpArgs<'_>) -> rupal_page::help::HelpOutput {
    use rupal_page::help::t;
    let p = |s: String| format!("<p>{s}</p>");
    Ok(match args.route_name {
        "help.page.filter" => Some(crate::help::page(&*args)),
        "filter.admin_overview" => Some(format!(
            "{}{}",
            p(t(
                "Text formats define how text is filtered for output and how HTML tags and other text is displayed, replaced, or removed. <strong>Improper text format configuration is a security risk.</strong> Learn more on the <a href=\":filter_help\">Filter module help page</a>.",
                &[(":filter_help", Value::str(&args.url("/admin/help/filter")))],
            )),
            p(t(
                "Text formats are presented on content editing pages in the order defined on this page. The first format available to a user will be selected by default.",
                &[],
            ))
        )),
        "entity.filter_format.edit_form" => Some(p(t(
            "A text format contains filters that change the display of user input; for example, stripping out malicious HTML or making URLs clickable. Filters are executed from top to bottom and the order is important, since one filter may prevent another filter from doing its job. For example, when URLs are converted into links before disallowed HTML tags are removed, all links may be removed. When this happens, the order of filters may need to be rearranged.",
            &[],
        ))),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roles_of_a_format() {
        let roles = vec![
            (
                "anonymous".to_owned(),
                arr(&[
                    ("label", Value::str("Anonymous user")),
                    ("permissions", list(&["use text format basic_html"])),
                ]),
            ),
            (
                "editor".to_owned(),
                arr(&[("label", Value::str("Editor")), ("permissions", list(&[]))]),
            ),
        ];
        assert_eq!(format_roles("basic_html", "plain_text", &roles).len(), 1);
        assert_eq!(format_roles("plain_text", "plain_text", &roles).len(), 2);
        assert_eq!(
            filter_title("filter_html"),
            "Limit allowed HTML tags and correct faulty HTML"
        );
    }
}
