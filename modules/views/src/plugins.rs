//! The Views plugins that Rupal ports, by plugin type (the attribute name
//! of the PHP class: `#[ViewsFilter('string')]` is `("Filter", "string")`).
//!
//! `tests/fixtures/core_plugins.tsv` lists all 227 plugins of Drupal core
//! (`tests/fixtures/list_plugins.py`); the guide `docs/guides/modules/views.md`
//! prints the remaining ones. An ID that is not here fails the view build
//! with [`crate::ViewsError::NotPorted`].

/// `(plugin type, plugin ID)` of each ported plugin.
pub const PORTED: &[(&str, &str)] = &[
    ("Access", "none"),
    ("Access", "perm"),
    ("Area", "entity"),
    ("Area", "node_listing_empty"),
    ("Area", "text"),
    ("Area", "text_custom"),
    ("Area", "display_link"),
    ("Area", "title"),
    ("Argument", "entity_target_id"),
    ("Argument", "file_fid"),
    ("Argument", "node_nid"),
    ("Argument", "numeric"),
    ("Argument", "string"),
    ("Argument", "taxonomy_index_tid"),
    ("ArgumentDefault", "node"),
    ("ArgumentDefault", "taxonomy_tid"),
    ("ArgumentValidator", "entity"),
    ("Cache", "none"),
    ("Cache", "tag"),
    ("Display", "attachment"),
    ("Display", "block"),
    ("Display", "default"),
    ("Display", "feed"),
    ("Display", "page"),
    ("ExposedForm", "basic"),
    ("Field", "comment_bulk_form"),
    ("Field", "commented_entity"),
    ("Field", "custom"),
    ("Field", "date"),
    ("Field", "dblog_message"),
    ("Field", "dblog_operations"),
    ("Field", "entity_link_delete"),
    ("Field", "entity_label"),
    ("Field", "entity_link_edit"),
    ("Field", "entity_operations"),
    ("Field", "field"),
    ("Field", "field_language"),
    ("Field", "term_name"),
    ("Field", "machine_name"),
    ("Field", "media_library_select_form"),
    // ModerationStateField: an EntityField with its own click sort (the
    // stored items say `plugin_id: field`).
    ("Field", "moderation_state_field"),
    ("Field", "rendered_entity"),
    ("Field", "bulk_form"),
    ("Field", "node_bulk_form"),
    ("Field", "numeric"),
    ("Field", "standard"),
    ("Field", "user_bulk_form"),
    ("Field", "user_roles"),
    ("Filter", "boolean"),
    ("Filter", "combine"),
    ("Filter", "dblog_types"),
    ("Filter", "file_status"),
    ("Filter", "bundle"),
    ("Filter", "in_operator"),
    ("Filter", "language"),
    ("Filter", "media_status"),
    ("Filter", "latest_translation_affected_revision"),
    ("Filter", "moderation_state_filter"),
    ("Filter", "node_status"),
    ("Filter", "numeric"),
    ("Filter", "string"),
    ("Filter", "user_permissions"),
    ("Filter", "user_roles"),
    ("Join", "standard"),
    ("Pager", "full"),
    ("Pager", "mini"),
    ("Pager", "none"),
    ("Pager", "some"),
    ("Query", "views_query"),
    ("Relationship", "standard"),
    ("Row", "entity:node"),
    ("Row", "fields"),
    ("Row", "node_rss"),
    ("Sort", "date"),
    ("Sort", "standard"),
    ("Style", "default"),
    ("Style", "grid_responsive"),
    ("Style", "html_list"),
    ("Style", "rss"),
    ("Style", "table"),
    // The node wizard of Views UI (modules/views_ui).
    ("Wizard", "node"),
    // query plugins (plugins_matrix golden).
    ("Access", "role"),
    ("Argument", "date"),
    ("Argument", "date_day"),
    ("Argument", "date_fulldate"),
    ("Argument", "date_month"),
    ("Argument", "date_week"),
    ("Argument", "date_year"),
    ("Argument", "date_year_month"),
    ("Argument", "node_type"),
    ("Argument", "null"),
    ("Argument", "many_to_one"),
    ("ArgumentDefault", "fixed"),
    ("ArgumentDefault", "raw"),
    ("ArgumentDefault", "query_parameter"),
    ("ArgumentDefault", "current_user"),
    ("ArgumentDefault", "user"),
    ("ArgumentDefault", "node_created"),
    ("ArgumentDefault", "node_changed"),
    ("ArgumentDefault", "date"),
    ("ArgumentValidator", "none"),
    ("ArgumentValidator", "numeric"),
    ("ExposedForm", "input_required"),
    ("Filter", "date"),
    ("Filter", "user_name"),
    ("Filter", "user_current"),
    ("Filter", "taxonomy_index_tid"),
    ("Filter", "many_to_one"),
    ("Filter", "list_field"),
    ("Relationship", "entity_reverse"),
    ("Relationship", "node_term_data"),
    ("Sort", "random"),
    ("Cache", "time"),
    // render plugins.
    ("Area", "messages"),
    ("Area", "result"),
    ("Field", "counter"),
    // field plugins, rows and styles of site builders.
    ("Field", "boolean"),
    ("Field", "markup"),
    ("Field", "url"),
    ("Field", "dropbutton"),
    ("Field", "entity_link"),
    ("Row", "entity:user"),
    ("Row", "rss_fields"),
    ("Style", "default_summary"),
    ("Style", "unformatted_summary"),
    ("Style", "grid"),
    // the default wizard of a site without node (modules/views_ui,
    // `wizard.rs`; golden `wizard_golden.rs` `users_wizard_views_equal_php`).
    ("Wizard", "users"),
    // rest's REST export of the wizards (`routes.rs`, `controller.rs`
    // `rest_export()`, `rupal_module_rest::views`).
    ("Display", "rest_export"),
    ("Row", "data_entity"),
    ("Style", "serializer"),
];

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn every_ported_plugin_exists_in_core() {
        let core = include_str!("../tests/fixtures/core_plugins.tsv");
        let all: Vec<(&str, &str)> = core
            .lines()
            .map(|l| {
                let mut p = l.split('\t');
                (p.next().unwrap(), p.next().unwrap())
            })
            .collect();
        assert_eq!(all.len(), 227);
        for p in PORTED {
            assert!(all.contains(p), "{p:?} is not a core plugin");
        }
        assert_eq!(
            PORTED.len(),
            130,
            "130 of 227 plugins are in scope and ported"
        );
    }

    /// `tests/fixtures/plugin_scope.tsv` (made by
    /// `parity/views-plugins/plugin_scope.py`) says which plugins are in
    /// scope and which are ported; its `ported` column must equal `PORTED`
    /// (rerun the script after a port).
    #[test]
    fn scope_list_matches_ported() {
        let scope = include_str!("../tests/fixtures/plugin_scope.tsv");
        let mut in_scope_missing = Vec::new();
        let mut rows = 0;
        for line in scope.lines().filter(|l| !l.starts_with('#')) {
            let c: Vec<&str> = line.split('\t').collect();
            assert_eq!(c.len(), 7, "{line}");
            let ported = PORTED.contains(&(c[0], c[1]));
            assert_eq!(
                ported,
                c[6] == "yes",
                "{}/{}: plugin_scope.tsv is stale, rerun parity/views-plugins/plugin_scope.py",
                c[0],
                c[1]
            );
            if c[3] == "in" && !ported {
                in_scope_missing.push(format!("{}/{}", c[0], c[1]));
            }
            rows += 1;
        }
        assert_eq!(rows, 227);
        assert_eq!(
            in_scope_missing,
            Vec::<String>::new(),
            "every in-scope plugin is ported"
        );
    }
}
