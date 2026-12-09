//! `locale.install` / `locale.post_update.php` update registrations.
//!
//! The installer takes the installed schema version and the existing post
//! updates from them. The bodies are not ported: running one fails.

rupal_update::hook_update_n!(
    "locale",
    11401,
    "Add a hash column to the {locale_file} table.",
    not_implemented
);
rupal_update::update_last_removed!("locale", 10300);
rupal_update::post_update!(
    "locale",
    "clear_sources",
    "Clear locale source information.",
    not_implemented
);
rupal_update::post_update!(
    "locale",
    "clear_translation_path_config",
    "Removes the translation.path config.",
    not_implemented
);
rupal_update::removed_post_updates!(
    "locale",
    [(
        "locale_post_update_clear_cache_for_old_translations",
        "9.0.0"
    ),]
);
