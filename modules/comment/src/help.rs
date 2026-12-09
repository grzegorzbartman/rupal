//! `CommentHooks::help()`: PHP's source
//! strings through `t()`; on Rupal's themes the wording table of
//! `rupal_string_translation::wording` leaves out the drupal.org
//! documentation sentences.

use rupal_page::help::{
    Help, HelpArgs, HelpEnv, HelpOutput, el, help_url, help_url_if, t, url_value,
};
use rupal_php_compat::Value;

/// `CommentHooks::help()`.
#[rupal_hook::hook(Help)]
pub fn help(args: &mut HelpArgs<'_>) -> HelpOutput {
    Ok(match args.route_name {
        "entity.comment_type.collection" => Some(entity_comment_type_collection()),
        "help.page.comment" => Some(page(&*args)),
        _ => None,
    })
}

/// The text of `entity.comment_type.collection`.
#[must_use]
pub fn entity_comment_type_collection() -> String {
    let mut o = String::new();
    o.push_str(&el("p", &t("This page provides a list of all comment types on the site and allows you to manage the fields, form and display settings for each.", &[])));
    o
}

/// The text of `help.page.comment`.
#[must_use]
pub fn page(env: &dyn HelpEnv) -> String {
    let mut o = String::new();
    o.push_str(&el("h2", &t("About", &[])));
    o.push_str(&el("p", &t("The Comment module allows users to comment on site content, set commenting defaults and permissions, and moderate comments. For more information, see the <a href=\":comment\">online documentation for the Comment module</a>.", &[(":comment", Value::str("https://www.drupal.org/documentation/modules/comment"))])));
    o.push_str(&el("h2", &t("Uses", &[])));
    o.push_str("<dl>");
    o.push_str(&el("dt", &t("Enabling commenting", &[])));
    o.push_str(&el("dd", &t("Comment functionality can be enabled for any entity sub-type (for example, a <a href=\":content-type\">content type</a>) by adding a <em>Comments</em> field on its <em>Manage fields page</em>. Adding or removing commenting for an entity through the user interface requires the <a href=\":field_ui\">Field UI</a> module to be installed, even though the commenting functionality works without it. For more information on fields and entities, see the <a href=\":field\">Field module help page</a>.", &[(":content-type", if env.module_exists("node") { url_value(env, "/admin/structure/types") } else { Value::str("#") }), (":field", help_url(env, "field")), (":field_ui", help_url_if(env, "field_ui"))])));
    o.push_str(&el("dt", &t("Configuring commenting settings", &[])));
    o.push_str(&el("dd", &t("Commenting settings can be configured by editing the <em>Comments</em> field on the <em>Manage fields page</em> of an entity type if the <em>Field UI module</em> is installed. Configuration includes the label of the comments field, the number of comments to be displayed, and whether they are shown in threaded list. Commenting can be configured as: <em>Open</em> to allow new comments, <em>Closed</em> to view existing comments, but prevent new comments, or <em>Hidden</em> to hide existing comments and prevent new comments. Changing this configuration for an entity type will not change existing entity items.", &[])));
    o.push_str(&el("dt", &t("Overriding default settings", &[])));
    o.push_str(&el("dd", &t("Users with the appropriate permissions can override the default commenting settings of an entity type when they create an item of that type.", &[])));
    o.push_str(&el("dt", &t("Adding comment types", &[])));
    o.push_str(&el("dd", &t("Additional <em>comment types</em> can be created per entity sub-type and added on the <a href=\":field\">Comment types page</a>. If there are multiple comment types available you can select the appropriate one after adding a <em>Comments field</em>.", &[(":field", url_value(env, "/admin/structure/comment"))])));
    o.push_str(&el("dt", &t("Approving and managing comments", &[])));
    o.push_str(&el("dd", &t("Comments from users who have the <em>Skip comment approval</em> permission are published immediately. All other comments are placed in the <a href=\":comment-approval\">Unapproved comments</a> queue, until a user who has permission to <em>Administer comments and comment settings</em> publishes or deletes them. Published comments can be bulk managed on the <a href=\":admin-comment\">Published comments</a> administration page. When a comment has no replies, it remains editable by its author, as long as the author has <em>Edit own comments</em> permission.", &[(":comment-approval", url_value(env, "/admin/content/comment/approval")), (":admin-comment", url_value(env, "/admin/content/comment"))])));
    o.push_str("</dl>");
    o
}
