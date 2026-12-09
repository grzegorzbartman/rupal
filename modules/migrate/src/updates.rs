//! `migrate.install` / `migrate.post_update.php` update registrations.

rupal_update::update_last_removed!("migrate", 10100);
rupal_update::removed_post_updates!(
    "migrate",
    [(
        "migrate_post_update_clear_migrate_source_count_cache",
        "10.0.0"
    )]
);
