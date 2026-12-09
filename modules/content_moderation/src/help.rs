//! `ContentModerationHooks::help()`: PHP's source
//! strings through `t()`; on Rupal's themes the wording table of
//! `rupal_string_translation::wording` leaves out the drupal.org
//! documentation sentences.

use rupal_page::help::{Help, HelpArgs, HelpEnv, HelpOutput, el, help_url, t, url_value};
use rupal_php_compat::Value;

/// `ContentModerationHooks::help()`.
#[rupal_hook::hook(Help)]
pub fn help(args: &mut HelpArgs<'_>) -> HelpOutput {
    Ok(match args.route_name {
        "help.page.content_moderation" => {
            Some(page(&*args, args.module_exists("views") && preloaded(args)))
        }
        _ => None,
    })
}

/// The text of `help.page.content_moderation`; `moderated_view`: the
/// `moderated_content` view exists and is enabled.
#[must_use]
pub fn page(env: &dyn HelpEnv, moderated_view: bool) -> String {
    let mut o = String::new();
    o.push_str(&el("h2", &t("About", &[])));
    o.push_str(&el("p", &t("The Content Moderation module allows you to expand on Drupal's \"unpublished\" and \"published\" states for content. It allows you to have a published version that is live, but have a separate working copy that is undergoing review before it is published. This is achieved by using <a href=\":workflows\">Workflows</a> to apply different states and transitions to entities as needed. For more information, see the <a href=\":content_moderation\">online documentation for the Content Moderation module</a>.", &[(":content_moderation", Value::str("https://www.drupal.org/documentation/modules/content_moderation")), (":workflows", help_url(env, "workflows"))])));
    o.push_str(&el("h2", &t("Uses", &[])));
    o.push_str("<dl>");
    o.push_str(&el("dt", &t("Applying workflows", &[])));
    o.push_str(&el("dd", &t("Content Moderation allows you to apply <a href=\":workflows\">Workflows</a> to content, content blocks, and other <a href=\":field_help\" title=\"Field module help, with background on content entities\">content entities</a>, to provide more fine-grained publishing options. For example, a Basic page might have states such as Draft and Published, with allowed transitions such as Draft to Published (making the current revision \"live\"), and Published to Draft (making a new draft revision of published content).", &[(":workflows", help_url(env, "workflows")), (":field_help", help_url(env, "field"))])));
    // `View::load('moderated_content')` exists and is enabled (views on).
    if moderated_view {
        o.push_str(&el("dt", &t("Moderating content", &[])));
        o.push_str(&el("dd", &t("You can view a list of content awaiting moderation on the <a href=\":moderated\">moderated content page</a>. This will show any content in an unpublished state, such as Draft or Archived, to help surface content that requires more work from content editors.", &[(":moderated", url_value(env, "/admin/content/moderated"))])));
    }
    o.push_str(&el(
        "dt",
        &t("Configure Content Moderation permissions", &[]),
    ));
    o.push_str(&el("dd", &t("Each transition is exposed as a permission. If a user has the permission for a transition, they can use the transition to change the state of the content item, from Draft to Published.", &[])));
    o.push_str("</dl>");
    o
}

/// The [`rupal_page::PagePreload`] key of the `moderated_content` view's status on `/admin/help/content_moderation`.
pub const PRELOAD: &str = "content_moderation.help_moderated_view";

fn preload<'a>(
    ctx: &'a rupal_page::PageContext,
    request: &'a std::sync::Arc<rupal_page::ControllerRequest>,
) -> rupal_page::PreloadFuture<'a> {
    Box::pin(async move {
        if !(ctx.request.route == "help.page"
            && ctx.request.raw_parameter("name") == Some("content_moderation"))
        {
            return Ok(None);
        }
        let storage = rupal_config::DatabaseStorage::cached(&request.services.conn);
        let view = storage
            .read("", "views.view.moderated_content")
            .await
            .map_err(|e| rupal_page::PageError::Setup(e.to_string()))?;
        let enabled = matches!(
            view.as_ref()
                .and_then(Value::as_array)
                .and_then(|v| v.get("status")),
            Some(Value::Bool(true))
        );
        Ok(Some(Value::Bool(enabled)))
    })
}

inventory::submit! {
    rupal_page::PagePreload { name: PRELOAD, run: preload }
}

/// The preloaded value of [`PRELOAD`].
fn preloaded(args: &HelpArgs<'_>) -> bool {
    args.ctx
        .request
        .preloaded
        .iter()
        .any(|(k, v)| k == PRELOAD && matches!(v, Value::Bool(true)))
}
