//! `filter.post_update.php` update registrations.

use rupal_php_compat::Value;
use rupal_update::{UpdateContext, UpdateFuture};

rupal_update::post_update!(
    "filter",
    "sort_allowed_html",
    "Sort allowed_html config in filter formats.",
    filter_post_update_sort_allowed_html
);
rupal_update::removed_post_updates!(
    "filter",
    [
        ("filter_post_update_sort_filters", "11.0.0"),
        ("filter_post_update_consolidate_filter_config", "11.0.0"),
    ]
);

/// `filter_post_update_sort_allowed_html()`: re-saves formats with an
/// enabled `filter_html` (the save sorts `allowed_html` in
/// `FilterFormat::preSave()`). Rupal's config entity save does not run that
/// pre-save step yet, so such a format fails loudly; others are untouched.
fn filter_post_update_sort_allowed_html<'a>(ctx: &'a mut UpdateContext<'_>) -> UpdateFuture<'a> {
    Box::pin(async move {
        let mut needs_save = Vec::new();
        let mut cb = |format: &rupal_config::entity::ConfigEntity| {
            let html_on = format
                .get("filters")
                .and_then(Value::as_array)
                .is_some_and(|filters| {
                    filters.iter().any(|(_, f)| {
                        f.get("id").and_then(Value::as_str) == Some("filter_html")
                            && matches!(f.get("status"), Some(Value::Bool(true)))
                    })
                });
            if html_on {
                needs_save.push(
                    format
                        .get("format")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_owned(),
                );
            }
            false
        };
        let r =
            rupal_update::config_entity_updater::update(ctx, "filter_format", Some(&mut cb), false)
                .await?;
        if !needs_save.is_empty() {
            return Err(rupal_update::UpdateError::NotImplemented(format!(
                "filter_post_update_sort_allowed_html(): saving {} (FilterFormat::preSave())",
                needs_save.join(", ")
            )));
        }
        Ok(r)
    })
}
