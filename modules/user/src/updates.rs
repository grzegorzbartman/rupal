//! `user.install` / `user.post_update.php` update registrations.

use rupal_update::{UpdateContext, UpdateFuture};

rupal_update::update_last_removed!("user", 10000);
rupal_update::post_update!(
    "user",
    "add_created_to_display",
    "Add hidden 'created' field to user entity view displays.",
    user_post_update_add_created_to_display
);
rupal_update::removed_post_updates!(
    "user",
    [
        ("user_post_update_enforce_order_of_permissions", "9.0.0"),
        ("user_post_update_update_roles", "10.0.0"),
        ("user_post_update_sort_permissions", "11.0.0"),
        ("user_post_update_sort_permissions_again", "11.0.0"),
    ]
);

/// `user_post_update_add_created_to_display()`: saves each user view display
/// without a `created` component (the save adds it to `hidden`, PHP
/// `EntityDisplayBase::init()`). Rupal's config entity save does not run the
/// display's `init()`, so a display that needs the save fails loudly; a site
/// without user view displays (minimal) has nothing to do.
fn user_post_update_add_created_to_display<'a>(ctx: &'a mut UpdateContext<'_>) -> UpdateFuture<'a> {
    Box::pin(async move {
        let mut needs_save = Vec::new();
        let mut cb = |d: &rupal_config::entity::ConfigEntity| {
            let is_user = d
                .get("targetEntityType")
                .and_then(rupal_php_compat::Value::as_str)
                == Some("user");
            let has_created = d.get("content").and_then(|c| c.get("created")).is_some();
            if is_user && !has_created {
                needs_save.push(
                    d.get("id")
                        .and_then(|v| v.as_str())
                        .unwrap_or_default()
                        .to_owned(),
                );
            }
            false
        };
        let r = rupal_update::config_entity_updater::update(
            ctx,
            "entity_view_display",
            Some(&mut cb),
            true,
        )
        .await?;
        if !needs_save.is_empty() {
            return Err(rupal_update::UpdateError::NotImplemented(format!(
                "user_post_update_add_created_to_display(): saving {} (EntityDisplayBase::init())",
                needs_save.join(", ")
            )));
        }
        Ok(r)
    })
}
