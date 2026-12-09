//! The import rules: one class and one action for each table and each
//! `key_value`/`key_value_expire` collection of a PHP Drupal 12 database.
//! The rules follow what Rupal does as built, not
//! the first plan text: see `docs/guides/import.md`.

use serde::Serialize;

/// What a table or collection is for Rupal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Class {
    /// Same schema and values (or PHP format) on both sides; Rupal reads it
    /// and writes the same format.
    Shared,
    /// Kept as it is; Rupal does not read it (PHP-derived data, or data of
    /// parts that are not ported yet).
    Unread,
    /// PHP format today, Rupal format (JSON) after the import.
    Converted,
    /// Derived runtime data that both sides rebuild (cache bins, cache tag
    /// checksums).
    Rebuilt,
    /// Runtime data in PHP format that Rupal cannot use (PHP sessions, locks,
    /// the PHP form cache); dropped.
    Dropped,
    /// A table with rows of several classes (`key_value`, `key_value_expire`,
    /// `queue`): see the collections.
    PerCollection,
    /// Not in the rules: kept, listed in the report for a person to check.
    Unknown,
}

/// What the importer does (non-dry-run).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    /// Nothing: the rows stay as they are.
    Keep,
    /// Delete all rows.
    Empty,
    /// Delete all rows on a one-way import; keep them with
    /// `--keep-php-format`, because PHP serves from them without a rebuild
    /// (the `router` table: PHP rebuilds it only on `drush cr`).
    EmptyOneWay,
    /// Delete the rows in PHP format; keep Rupal's rows.
    DeletePhpRows,
    /// Rewrite each PHP `serialize()` value as JSON when the conversion is
    /// lossless; keep (and report) the others.
    ConvertToJson,
    /// Rewrite each installed entity/field definition (PHP objects of the
    /// six allowlisted classes) as the JSON of its typed value
    /// (`crate::definitions`); keep (and report) a
    /// row that does not parse.
    ConvertDefinitions,
    /// Rewrite each temp store item as Rupal's JSON item when its data has
    /// no objects; delete (and report) the others (`crate::tempstore`).
    ConvertTempstore,
}

/// The rule of one table or collection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Rule {
    /// The class.
    pub class: Class,
    /// The action.
    pub action: Action,
    /// Why (one line).
    pub reason: &'static str,
}

const fn rule(class: Class, action: Action, reason: &'static str) -> Rule {
    Rule {
        class,
        action,
        reason,
    }
}

/// Tables of `hook_schema()` and of lazily created PHP tables that hold site
/// data in the same format on both sides.
const SHARED_TABLES: &[(&str, &str)] = &[
    (
        "config",
        "config: PHP serialize() of arrays, read and written by Rupal",
    ),
    (
        "watchdog",
        "dblog: variables in PHP format, written by Rupal",
    ),
    (
        "menu_tree",
        "menu links: PHP format with the TranslatableMarkup allowlist, read and written by Rupal",
    ),
    ("flood", "flood: no serialized column, same values"),
    (
        "node_access",
        "node grants: same rows (node_access_rebuild)",
    ),
    ("taxonomy_index", "taxonomy: same rows"),
    ("users_data", "user data: PHP serialize() of scalars/arrays"),
    ("file_usage", "file usage: same rows"),
    (
        "inline_block_usage",
        "layout_builder hook_schema(): same rows (not ported)",
    ),
    (
        "comment_entity_statistics",
        "comment hook_schema(): same rows (not ported)",
    ),
    (
        "locales_source",
        "locale hook_schema(): same rows (not ported)",
    ),
    (
        "locales_target",
        "locale hook_schema(): same rows (not ported)",
    ),
    (
        "locales_location",
        "locale hook_schema(): same rows (not ported)",
    ),
    (
        "locale_file",
        "locale hook_schema(): same rows (not ported)",
    ),
    (
        "workspace_association",
        "workspaces hook_schema(): same rows (not ported)",
    ),
    (
        "workspace_association_revision",
        "workspaces hook_schema(): same rows (not ported)",
    ),
];

/// PHP-derived tables that Rupal does not read.
const UNREAD_TABLES: &[(&str, &str)] = &[
    (
        "config_export",
        "config module export storage (derived from config); Rupal exports from config",
    ),
    (
        "config_import",
        "config module import storage (derived); Rupal imports from the sync files",
    ),
];

/// The rule of a table (name without the table prefix).
#[must_use]
pub fn table_rule(table: &str, entity_tables: &dyn Fn(&str) -> bool) -> Rule {
    if let Some((_, reason)) = SHARED_TABLES.iter().find(|(t, _)| *t == table) {
        return rule(Class::Shared, Action::Keep, reason);
    }
    if let Some((_, reason)) = UNREAD_TABLES.iter().find(|(t, _)| *t == table) {
        return rule(Class::Unread, Action::Keep, reason);
    }
    match table {
        "router" => rule(
            Class::Rebuilt,
            Action::EmptyOneWay,
            "PHP's dumped routes; Rupal builds its route table in memory at boot; PHP rebuilds the table on drush cr. Kept with --keep-php-format: PHP serves from it without a rebuild",
        ),
        "cachetags" => rule(
            Class::Rebuilt,
            Action::Empty,
            "cache tag counters: emptied together with every bin, so no old item can match a reset counter",
        ),
        "cache_container" => rule(
            Class::Rebuilt,
            Action::Empty,
            "PHP's compiled service container; Rupal's kernel is compiled in; PHP compiles a new one on its next request",
        ),
        t if t.starts_with("cache_") => rule(
            Class::Rebuilt,
            Action::Empty,
            "cache bin: PHP rows are misses for Rupal, Rupal rows break PHP; rebuilt on demand",
        ),
        "sessions" => rule(
            Class::Dropped,
            Action::DeletePhpRows,
            "PHP session data is never a Rupal session: every user logs in again",
        ),
        "semaphore" => rule(
            Class::Dropped,
            Action::Empty,
            "locks of PHP processes; the PHP site must be stopped during the import",
        ),
        "batch" => rule(
            Class::Dropped,
            Action::Empty,
            "running PHP batches (serialized PHP callables); cannot continue in Rupal",
        ),
        "key_value" | "key_value_expire" | "queue" => rule(
            Class::PerCollection,
            Action::Keep,
            "rows of several classes: see the collections",
        ),
        t if entity_tables(t) => rule(
            Class::Shared,
            Action::Keep,
            "content entity table (from entity.storage_schema.sql): same schema and values",
        ),
        _ => rule(
            Class::Unknown,
            Action::Keep,
            "not in the import rules (contrib module or leftover table): kept, check it",
        ),
    }
}

/// The `state` keys that Rupal writes in PHP format (`docs/guides/
/// data-formats.md`): PHP reads them at boot, and the cron
/// and update module keys. The import
/// keeps them as they are, so an imported site has the formats of a site
/// that Rupal installed.
pub const PHP_FORMAT_STATE_KEYS: &[&str] = &[
    "install_time",
    "install_task",
    "system.cron_key",
    "asset.css_js_query_string",
    "system.profile.files",
    "system.maintenance_mode",
    "node.node_access_needs_rebuild",
    "system.cron_last",
    "update.last_check",
    "update.last_email_notification",
];

/// The rule of one row when it differs from its collection's rule: the
/// `state` keys of [`PHP_FORMAT_STATE_KEYS`] are shared rows in PHP format.
#[must_use]
pub fn key_rule(table: &str, collection: &str, name: &str) -> Option<Rule> {
    (table == "key_value" && collection == "state" && PHP_FORMAT_STATE_KEYS.contains(&name)).then(
        || {
            rule(
                Class::Shared,
                Action::Keep,
                "a state key Rupal writes in PHP format",
            )
        },
    )
}

/// The rule of a collection of `key_value`, `key_value_expire` or a queue
/// name of `queue`.
#[must_use]
pub fn collection_rule(table: &str, collection: &str) -> Rule {
    match (table, collection) {
        ("key_value", "state") => rule(
            Class::Converted,
            Action::ConvertToJson,
            "Rupal owns state and writes JSON; each value is converted only when JSON gives back the same PHP value; the boot keys Rupal writes in PHP format are kept",
        ),
        ("key_value", "system.schema" | "post_update" | "core.equivalent_updates") => rule(
            Class::Shared,
            Action::Keep,
            "update bookkeeping: Rupal reads and writes PHP format",
        ),
        ("key_value", c) if c.starts_with("config.entity.key_store.") => rule(
            Class::Shared,
            Action::Keep,
            "config entity key store: PHP arrays, written in PHP format by the installer",
        ),
        ("key_value", "entity_autocomplete") => rule(
            Class::Shared,
            Action::Keep,
            "entity autocomplete selection settings (PHP arrays by HMAC key): Rupal reads and writes them in PHP format",
        ),
        ("key_value", "media") => rule(
            Class::Shared,
            Action::Keep,
            "oEmbed providers: PHP serialized Provider/Endpoint objects, read and written in PHP format by Rupal",
        ),
        ("key_value" | "key_value_expire", "announcements_feed") => rule(
            Class::Shared,
            Action::Keep,
            "announcements feed items and last fetch time: PHP format on both sides",
        ),
        ("key_value", "update_fetch_task")
        | ("key_value_expire", "update" | "update_available_releases")
        | ("queue", "update_fetch_tasks") => rule(
            Class::Shared,
            Action::Keep,
            "update module data: PHP format on both sides, the same bytes as PHP's rows",
        ),
        ("key_value", "entity.definitions.installed") => rule(
            Class::Converted,
            Action::ConvertDefinitions,
            "PHP objects of 6 allowlisted entity/field definition classes: read into typed values and stored as their JSON; compared with Rupal's definitions",
        ),
        ("key_value", "entity.storage_schema.sql") => rule(
            Class::Converted,
            Action::ConvertToJson,
            "PHP arrays of the installed storage schema: JSON where lossless; compared with Rupal's schema",
        ),
        ("key_value", "entity.definitions.bundle_field_map") => rule(
            Class::Shared,
            Action::Keep,
            "PHP arrays; Rupal's module installer reads and writes them in PHP format",
        ),
        ("key_value", "hook_data") => rule(
            Class::Rebuilt,
            Action::Empty,
            "PHP container hook data: PHP writes it when it compiles its container (emptied with cache_container); Rupal has typed hooks",
        ),
        ("key_value_expire", "form" | "form_state") => rule(
            Class::Dropped,
            Action::DeletePhpRows,
            "PHP form cache (form arrays and FormState data with objects, at most 6 hours); forms are built again",
        ),
        ("key_value_expire", "tempstore.shared.views") => rule(
            Class::Shared,
            Action::Keep,
            "Views UI edit sessions: PHP's serialized ViewUI items, read and written in PHP format by Rupal",
        ),
        ("key_value_expire", c) if c.starts_with("tempstore.") => rule(
            Class::Converted,
            Action::ConvertTempstore,
            "temp store items (PHP stdClass): converted to Rupal's JSON item when the data has no objects, else deleted (a PHP edit session Rupal cannot resume); expire unchanged",
        ),
        ("queue", _) => rule(
            Class::Converted,
            Action::ConvertToJson,
            "queue item data: Rust format; converted to JSON where lossless, items with objects are kept in PHP format and listed",
        ),
        _ => rule(
            Class::Unknown,
            Action::Keep,
            "not in the import rules: kept; the report says whether Rupal can read its values",
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables() {
        let none = |_: &str| false;
        assert_eq!(table_rule("cache_render", &none).action, Action::Empty);
        assert_eq!(table_rule("cachetags", &none).action, Action::Empty);
        assert_eq!(table_rule("sessions", &none).action, Action::DeletePhpRows);
        assert_eq!(table_rule("config", &none).class, Class::Shared);
        assert_eq!(table_rule("router", &none).action, Action::EmptyOneWay);
        assert_eq!(table_rule("cache_container", &none).action, Action::Empty);
        assert_eq!(table_rule("config_export", &none).class, Class::Unread);
        assert_eq!(table_rule("node_field_data", &none).class, Class::Unknown);
        let entity = |t: &str| t == "node_field_data";
        assert_eq!(table_rule("node_field_data", &entity).class, Class::Shared);
        assert_eq!(table_rule("key_value", &none).class, Class::PerCollection);
    }

    #[test]
    fn collections() {
        assert_eq!(
            collection_rule("key_value", "state").action,
            Action::ConvertToJson
        );
        assert_eq!(
            collection_rule("key_value", "system.schema").class,
            Class::Shared
        );
        assert_eq!(
            collection_rule("key_value", "config.entity.key_store.view").class,
            Class::Shared
        );
        assert_eq!(
            collection_rule("key_value", "entity.definitions.installed").action,
            Action::ConvertDefinitions
        );
        assert_eq!(
            collection_rule("key_value", "entity.storage_schema.sql").action,
            Action::ConvertToJson
        );
        assert_eq!(
            collection_rule("key_value_expire", "tempstore.private.field_ui").action,
            Action::ConvertTempstore
        );
        assert_eq!(
            collection_rule("key_value_expire", "form").action,
            Action::DeletePhpRows
        );
        assert_eq!(
            collection_rule("key_value", "update_fetch_task").class,
            Class::Shared
        );
        assert_eq!(
            collection_rule("queue", "update_fetch_tasks").action,
            Action::Keep
        );
        assert_eq!(
            key_rule("key_value", "state", "update.last_check").map(|r| r.action),
            Some(Action::Keep)
        );
        assert_eq!(
            collection_rule("key_value_expire", "tempstore.shared.views").action,
            Action::Keep
        );
        assert_eq!(
            collection_rule("key_value", "hook_data").action,
            Action::Empty
        );
        assert_eq!(
            collection_rule("queue", "locale_translation").action,
            Action::ConvertToJson
        );
        assert_eq!(
            key_rule("key_value", "state", "system.profile.files").map(|r| r.action),
            Some(Action::Keep)
        );
        assert_eq!(key_rule("key_value", "state", "system.private_key"), None);
        assert_eq!(key_rule("key_value", "media", "install_time"), None);
    }
}
