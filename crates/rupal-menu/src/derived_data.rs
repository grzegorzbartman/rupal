//! The local task and local action derivatives of derivers that Rupal does
//! not run (per base plugin ID, the derivative definitions as PHP has them
//! after the `local_tasks` alters; titles as `{"__translatable": s,
//! "context": c}`). Rupal's declaration: drafted once
//! from PHP Drupal 12.0.0-rc1's definitions (the derivative part of
//! `tests/fixtures/menu.json`) and maintained here.

use rupal_php_compat::val::Val::{self, Int, List, Map, Null, Str};

pub(crate) static DERIVED: Val = Map(&[
    (
        "local_tasks",
        Map(&[
            ("field_ui.fields", LOCAL_TASKS_FIELD_UI_FIELDS),
            ("layout_builder_ui", LOCAL_TASKS_LAYOUT_BUILDER_UI),
            ("entity.version_history", LOCAL_TASKS_ENTITY_VERSION_HISTORY),
            (
                "entity.bundle.permission_form",
                LOCAL_TASKS_ENTITY_BUNDLE_PERMISSION_FORM,
            ),
            ("views_view", LOCAL_TASKS_VIEWS_VIEW),
        ]),
    ),
    (
        "local_actions",
        Map(&[(
            "field_ui.field_storage_config_add",
            LOCAL_ACTIONS_FIELD_UI_FIELD_STORAGE_CONFIG_ADD,
        )]),
    ),
]);

const LOCAL_TASKS_FIELD_UI_FIELDS: Val = Map(&[
    (
        "field_ui.fields:overview_block_content",
        Map(&[
            ("route_name", Str("entity.block_content.field_ui_fields")),
            ("route_parameters", List(&[])),
            (
                "title",
                Map(&[
                    ("__translatable", Str("Manage fields")),
                    ("context", Str("")),
                ]),
            ),
            ("base_route", Str("entity.block_content_type.edit_form")),
            ("parent_id", Null),
            ("weight", Int(1)),
            ("options", List(&[])),
            ("class", Str("Drupal\\Core\\Menu\\LocalTaskDefault")),
            ("provider", Str("field_ui")),
        ]),
    ),
    (
        "field_ui.fields:form_display_overview_block_content",
        Map(&[
            (
                "route_name",
                Str("entity.entity_form_display.block_content.default"),
            ),
            ("route_parameters", List(&[])),
            (
                "title",
                Map(&[
                    ("__translatable", Str("Manage form display")),
                    ("context", Str("")),
                ]),
            ),
            ("base_route", Str("entity.block_content_type.edit_form")),
            ("parent_id", Null),
            ("weight", Int(2)),
            ("options", List(&[])),
            ("class", Str("Drupal\\Core\\Menu\\LocalTaskDefault")),
            ("provider", Str("field_ui")),
        ]),
    ),
    (
        "field_ui.fields:display_overview_block_content",
        Map(&[
            (
                "route_name",
                Str("entity.entity_view_display_overview.block_content"),
            ),
            ("route_parameters", List(&[])),
            (
                "title",
                Map(&[
                    ("__translatable", Str("Manage display")),
                    ("context", Str("")),
                ]),
            ),
            ("base_route", Str("entity.block_content_type.edit_form")),
            ("parent_id", Null),
            ("weight", Int(3)),
            ("options", List(&[])),
            ("class", Str("Drupal\\Core\\Menu\\LocalTaskDefault")),
            ("provider", Str("field_ui")),
        ]),
    ),
    (
        "field_ui.fields:field_edit_block_content",
        Map(&[
            (
                "route_name",
                Str("entity.field_config.block_content_field_edit_form"),
            ),
            ("route_parameters", List(&[])),
            (
                "title",
                Map(&[("__translatable", Str("Edit")), ("context", Str(""))]),
            ),
            (
                "base_route",
                Str("entity.field_config.block_content_field_edit_form"),
            ),
            ("parent_id", Null),
            ("weight", Null),
            ("options", List(&[])),
            ("class", Str("Drupal\\Core\\Menu\\LocalTaskDefault")),
            ("provider", Str("field_ui")),
        ]),
    ),
    (
        "field_ui.fields:field_form_display_default_block_content",
        Map(&[
            (
                "route_name",
                Str("entity.entity_form_display.block_content.default"),
            ),
            ("route_parameters", List(&[])),
            ("title", Str("Default")),
            ("base_route", Str("entity.block_content_type.edit_form")),
            (
                "parent_id",
                Str("field_ui.fields:form_display_overview_block_content"),
            ),
            ("weight", Int(-1)),
            ("options", List(&[])),
            ("class", Str("Drupal\\Core\\Menu\\LocalTaskDefault")),
            ("provider", Str("field_ui")),
        ]),
    ),
    (
        "field_ui.fields:field_display_overview_block_content",
        Map(&[
            (
                "route_name",
                Str("entity.entity_view_display_overview.block_content"),
            ),
            ("route_parameters", List(&[])),
            ("title", Str("Overview")),
            ("base_route", Str("entity.block_content_type.edit_form")),
            (
                "parent_id",
                Str("field_ui.fields:display_overview_block_content"),
            ),
            ("weight", Int(-2)),
            ("options", List(&[])),
            ("class", Str("Drupal\\Core\\Menu\\LocalTaskDefault")),
            ("provider", Str("field_ui")),
        ]),
    ),
    (
        "field_ui.fields:field_display_default_block_content",
        Map(&[
            (
                "route_name",
                Str("entity.entity_view_display.block_content.default"),
            ),
            ("route_parameters", List(&[])),
            ("title", Str("Default")),
            ("base_route", Str("entity.block_content_type.edit_form")),
            (
                "parent_id",
                Str("field_ui.fields:display_overview_block_content"),
            ),
            ("weight", Int(-1)),
            ("options", List(&[])),
            ("class", Str("Drupal\\Core\\Menu\\LocalTaskDefault")),
            ("provider", Str("field_ui")),
        ]),
    ),
    (
        "field_ui.fields:field_display_full_block_content",
        Map(&[
            (
                "route_name",
                Str("entity.entity_view_display.block_content.view_mode"),
            ),
            ("route_parameters", Map(&[("view_mode_name", Str("full"))])),
            ("title", Str("Full")),
            ("base_route", Str("entity.block_content_type.edit_form")),
            (
                "parent_id",
                Str("field_ui.fields:display_overview_block_content"),
            ),
            ("weight", Int(0)),
            ("options", List(&[])),
            ("class", Str("Drupal\\Core\\Menu\\LocalTaskDefault")),
            (
                "cache_tags",
                List(&[Str("config:entity_view_display_list")]),
            ),
            ("provider", Str("field_ui")),
        ]),
    ),
    (
        "field_ui.fields:overview_node",
        Map(&[
            ("route_name", Str("entity.node.field_ui_fields")),
            ("route_parameters", List(&[])),
            (
                "title",
                Map(&[
                    ("__translatable", Str("Manage fields")),
                    ("context", Str("")),
                ]),
            ),
            ("base_route", Str("entity.node_type.edit_form")),
            ("parent_id", Null),
            ("weight", Int(1)),
            ("options", List(&[])),
            ("class", Str("Drupal\\Core\\Menu\\LocalTaskDefault")),
            ("provider", Str("field_ui")),
        ]),
    ),
    (
        "field_ui.fields:form_display_overview_node",
        Map(&[
            ("route_name", Str("entity.entity_form_display.node.default")),
            ("route_parameters", List(&[])),
            (
                "title",
                Map(&[
                    ("__translatable", Str("Manage form display")),
                    ("context", Str("")),
                ]),
            ),
            ("base_route", Str("entity.node_type.edit_form")),
            ("parent_id", Null),
            ("weight", Int(2)),
            ("options", List(&[])),
            ("class", Str("Drupal\\Core\\Menu\\LocalTaskDefault")),
            ("provider", Str("field_ui")),
        ]),
    ),
    (
        "field_ui.fields:display_overview_node",
        Map(&[
            (
                "route_name",
                Str("entity.entity_view_display_overview.node"),
            ),
            ("route_parameters", List(&[])),
            (
                "title",
                Map(&[
                    ("__translatable", Str("Manage display")),
                    ("context", Str("")),
                ]),
            ),
            ("base_route", Str("entity.node_type.edit_form")),
            ("parent_id", Null),
            ("weight", Int(3)),
            ("options", List(&[])),
            ("class", Str("Drupal\\Core\\Menu\\LocalTaskDefault")),
            ("provider", Str("field_ui")),
        ]),
    ),
    (
        "field_ui.fields:field_edit_node",
        Map(&[
            (
                "route_name",
                Str("entity.field_config.node_field_edit_form"),
            ),
            ("route_parameters", List(&[])),
            (
                "title",
                Map(&[("__translatable", Str("Edit")), ("context", Str(""))]),
            ),
            (
                "base_route",
                Str("entity.field_config.node_field_edit_form"),
            ),
            ("parent_id", Null),
            ("weight", Null),
            ("options", List(&[])),
            ("class", Str("Drupal\\Core\\Menu\\LocalTaskDefault")),
            ("provider", Str("field_ui")),
        ]),
    ),
    (
        "field_ui.fields:field_form_display_default_node",
        Map(&[
            ("route_name", Str("entity.entity_form_display.node.default")),
            ("route_parameters", List(&[])),
            ("title", Str("Default")),
            ("base_route", Str("entity.node_type.edit_form")),
            (
                "parent_id",
                Str("field_ui.fields:form_display_overview_node"),
            ),
            ("weight", Int(-1)),
            ("options", List(&[])),
            ("class", Str("Drupal\\Core\\Menu\\LocalTaskDefault")),
            ("provider", Str("field_ui")),
        ]),
    ),
    (
        "field_ui.fields:field_display_overview_node",
        Map(&[
            (
                "route_name",
                Str("entity.entity_view_display_overview.node"),
            ),
            ("route_parameters", List(&[])),
            ("title", Str("Overview")),
            ("base_route", Str("entity.node_type.edit_form")),
            ("parent_id", Str("field_ui.fields:display_overview_node")),
            ("weight", Int(-2)),
            ("options", List(&[])),
            ("class", Str("Drupal\\Core\\Menu\\LocalTaskDefault")),
            ("provider", Str("field_ui")),
        ]),
    ),
    (
        "field_ui.fields:field_display_default_node",
        Map(&[
            ("route_name", Str("entity.entity_view_display.node.default")),
            ("route_parameters", List(&[])),
            ("title", Str("Default")),
            ("base_route", Str("entity.node_type.edit_form")),
            ("parent_id", Str("field_ui.fields:display_overview_node")),
            ("weight", Int(-1)),
            ("options", List(&[])),
            ("class", Str("Drupal\\Core\\Menu\\LocalTaskDefault")),
            ("provider", Str("field_ui")),
        ]),
    ),
    (
        "field_ui.fields:field_display_full_node",
        Map(&[
            (
                "route_name",
                Str("entity.entity_view_display.node.view_mode"),
            ),
            ("route_parameters", Map(&[("view_mode_name", Str("full"))])),
            ("title", Str("Full content")),
            ("base_route", Str("entity.node_type.edit_form")),
            ("parent_id", Str("field_ui.fields:display_overview_node")),
            ("weight", Int(0)),
            ("options", List(&[])),
            ("class", Str("Drupal\\Core\\Menu\\LocalTaskDefault")),
            (
                "cache_tags",
                List(&[Str("config:entity_view_display_list")]),
            ),
            ("provider", Str("field_ui")),
        ]),
    ),
    (
        "field_ui.fields:field_display_rss_node",
        Map(&[
            (
                "route_name",
                Str("entity.entity_view_display.node.view_mode"),
            ),
            ("route_parameters", Map(&[("view_mode_name", Str("rss"))])),
            ("title", Str("RSS")),
            ("base_route", Str("entity.node_type.edit_form")),
            ("parent_id", Str("field_ui.fields:display_overview_node")),
            ("weight", Int(1)),
            ("options", List(&[])),
            ("class", Str("Drupal\\Core\\Menu\\LocalTaskDefault")),
            (
                "cache_tags",
                List(&[Str("config:entity_view_display_list")]),
            ),
            ("provider", Str("field_ui")),
        ]),
    ),
    (
        "field_ui.fields:field_display_teaser_node",
        Map(&[
            (
                "route_name",
                Str("entity.entity_view_display.node.view_mode"),
            ),
            (
                "route_parameters",
                Map(&[("view_mode_name", Str("teaser"))]),
            ),
            ("title", Str("Teaser")),
            ("base_route", Str("entity.node_type.edit_form")),
            ("parent_id", Str("field_ui.fields:display_overview_node")),
            ("weight", Int(2)),
            ("options", List(&[])),
            ("class", Str("Drupal\\Core\\Menu\\LocalTaskDefault")),
            (
                "cache_tags",
                List(&[Str("config:entity_view_display_list")]),
            ),
            ("provider", Str("field_ui")),
        ]),
    ),
    (
        "field_ui.fields:overview_taxonomy_term",
        Map(&[
            ("route_name", Str("entity.taxonomy_term.field_ui_fields")),
            ("route_parameters", List(&[])),
            (
                "title",
                Map(&[
                    ("__translatable", Str("Manage fields")),
                    ("context", Str("")),
                ]),
            ),
            (
                "base_route",
                Str("entity.taxonomy_vocabulary.overview_form"),
            ),
            ("parent_id", Null),
            ("weight", Int(1)),
            ("options", List(&[])),
            ("class", Str("Drupal\\Core\\Menu\\LocalTaskDefault")),
            ("provider", Str("field_ui")),
        ]),
    ),
    (
        "field_ui.fields:form_display_overview_taxonomy_term",
        Map(&[
            (
                "route_name",
                Str("entity.entity_form_display.taxonomy_term.default"),
            ),
            ("route_parameters", List(&[])),
            (
                "title",
                Map(&[
                    ("__translatable", Str("Manage form display")),
                    ("context", Str("")),
                ]),
            ),
            (
                "base_route",
                Str("entity.taxonomy_vocabulary.overview_form"),
            ),
            ("parent_id", Null),
            ("weight", Int(2)),
            ("options", List(&[])),
            ("class", Str("Drupal\\Core\\Menu\\LocalTaskDefault")),
            ("provider", Str("field_ui")),
        ]),
    ),
    (
        "field_ui.fields:display_overview_taxonomy_term",
        Map(&[
            (
                "route_name",
                Str("entity.entity_view_display_overview.taxonomy_term"),
            ),
            ("route_parameters", List(&[])),
            (
                "title",
                Map(&[
                    ("__translatable", Str("Manage display")),
                    ("context", Str("")),
                ]),
            ),
            (
                "base_route",
                Str("entity.taxonomy_vocabulary.overview_form"),
            ),
            ("parent_id", Null),
            ("weight", Int(3)),
            ("options", List(&[])),
            ("class", Str("Drupal\\Core\\Menu\\LocalTaskDefault")),
            ("provider", Str("field_ui")),
        ]),
    ),
    (
        "field_ui.fields:field_edit_taxonomy_term",
        Map(&[
            (
                "route_name",
                Str("entity.field_config.taxonomy_term_field_edit_form"),
            ),
            ("route_parameters", List(&[])),
            (
                "title",
                Map(&[("__translatable", Str("Edit")), ("context", Str(""))]),
            ),
            (
                "base_route",
                Str("entity.field_config.taxonomy_term_field_edit_form"),
            ),
            ("parent_id", Null),
            ("weight", Null),
            ("options", List(&[])),
            ("class", Str("Drupal\\Core\\Menu\\LocalTaskDefault")),
            ("provider", Str("field_ui")),
        ]),
    ),
    (
        "field_ui.fields:field_form_display_default_taxonomy_term",
        Map(&[
            (
                "route_name",
                Str("entity.entity_form_display.taxonomy_term.default"),
            ),
            ("route_parameters", List(&[])),
            ("title", Str("Default")),
            (
                "base_route",
                Str("entity.taxonomy_vocabulary.overview_form"),
            ),
            (
                "parent_id",
                Str("field_ui.fields:form_display_overview_taxonomy_term"),
            ),
            ("weight", Int(-1)),
            ("options", List(&[])),
            ("class", Str("Drupal\\Core\\Menu\\LocalTaskDefault")),
            ("provider", Str("field_ui")),
        ]),
    ),
    (
        "field_ui.fields:field_display_overview_taxonomy_term",
        Map(&[
            (
                "route_name",
                Str("entity.entity_view_display_overview.taxonomy_term"),
            ),
            ("route_parameters", List(&[])),
            ("title", Str("Overview")),
            (
                "base_route",
                Str("entity.taxonomy_vocabulary.overview_form"),
            ),
            (
                "parent_id",
                Str("field_ui.fields:display_overview_taxonomy_term"),
            ),
            ("weight", Int(-2)),
            ("options", List(&[])),
            ("class", Str("Drupal\\Core\\Menu\\LocalTaskDefault")),
            ("provider", Str("field_ui")),
        ]),
    ),
    (
        "field_ui.fields:field_display_default_taxonomy_term",
        Map(&[
            (
                "route_name",
                Str("entity.entity_view_display.taxonomy_term.default"),
            ),
            ("route_parameters", List(&[])),
            ("title", Str("Default")),
            (
                "base_route",
                Str("entity.taxonomy_vocabulary.overview_form"),
            ),
            (
                "parent_id",
                Str("field_ui.fields:display_overview_taxonomy_term"),
            ),
            ("weight", Int(-1)),
            ("options", List(&[])),
            ("class", Str("Drupal\\Core\\Menu\\LocalTaskDefault")),
            ("provider", Str("field_ui")),
        ]),
    ),
    (
        "field_ui.fields:field_display_full_taxonomy_term",
        Map(&[
            (
                "route_name",
                Str("entity.entity_view_display.taxonomy_term.view_mode"),
            ),
            ("route_parameters", Map(&[("view_mode_name", Str("full"))])),
            ("title", Str("Taxonomy term page")),
            (
                "base_route",
                Str("entity.taxonomy_vocabulary.overview_form"),
            ),
            (
                "parent_id",
                Str("field_ui.fields:display_overview_taxonomy_term"),
            ),
            ("weight", Int(0)),
            ("options", List(&[])),
            ("class", Str("Drupal\\Core\\Menu\\LocalTaskDefault")),
            (
                "cache_tags",
                List(&[Str("config:entity_view_display_list")]),
            ),
            ("provider", Str("field_ui")),
        ]),
    ),
    (
        "field_ui.fields:overview_user",
        Map(&[
            ("route_name", Str("entity.user.field_ui_fields")),
            ("route_parameters", List(&[])),
            (
                "title",
                Map(&[
                    ("__translatable", Str("Manage fields")),
                    ("context", Str("")),
                ]),
            ),
            ("base_route", Str("entity.user.admin_form")),
            ("parent_id", Null),
            ("weight", Int(1)),
            ("options", List(&[])),
            ("class", Str("Drupal\\Core\\Menu\\LocalTaskDefault")),
            ("provider", Str("field_ui")),
        ]),
    ),
    (
        "field_ui.fields:form_display_overview_user",
        Map(&[
            ("route_name", Str("entity.entity_form_display.user.default")),
            ("route_parameters", List(&[])),
            (
                "title",
                Map(&[
                    ("__translatable", Str("Manage form display")),
                    ("context", Str("")),
                ]),
            ),
            ("base_route", Str("entity.user.admin_form")),
            ("parent_id", Null),
            ("weight", Int(2)),
            ("options", List(&[])),
            ("class", Str("Drupal\\Core\\Menu\\LocalTaskDefault")),
            ("provider", Str("field_ui")),
        ]),
    ),
    (
        "field_ui.fields:display_overview_user",
        Map(&[
            (
                "route_name",
                Str("entity.entity_view_display_overview.user"),
            ),
            ("route_parameters", List(&[])),
            (
                "title",
                Map(&[
                    ("__translatable", Str("Manage display")),
                    ("context", Str("")),
                ]),
            ),
            ("base_route", Str("entity.user.admin_form")),
            ("parent_id", Null),
            ("weight", Int(3)),
            ("options", List(&[])),
            ("class", Str("Drupal\\Core\\Menu\\LocalTaskDefault")),
            ("provider", Str("field_ui")),
        ]),
    ),
    (
        "field_ui.fields:field_edit_user",
        Map(&[
            (
                "route_name",
                Str("entity.field_config.user_field_edit_form"),
            ),
            ("route_parameters", List(&[])),
            (
                "title",
                Map(&[("__translatable", Str("Edit")), ("context", Str(""))]),
            ),
            (
                "base_route",
                Str("entity.field_config.user_field_edit_form"),
            ),
            ("parent_id", Null),
            ("weight", Null),
            ("options", List(&[])),
            ("class", Str("Drupal\\Core\\Menu\\LocalTaskDefault")),
            ("provider", Str("field_ui")),
        ]),
    ),
    (
        "field_ui.fields:field_form_display_default_user",
        Map(&[
            ("route_name", Str("entity.entity_form_display.user.default")),
            ("route_parameters", List(&[])),
            ("title", Str("Default")),
            ("base_route", Str("entity.user.admin_form")),
            (
                "parent_id",
                Str("field_ui.fields:form_display_overview_user"),
            ),
            ("weight", Int(-1)),
            ("options", List(&[])),
            ("class", Str("Drupal\\Core\\Menu\\LocalTaskDefault")),
            ("provider", Str("field_ui")),
        ]),
    ),
    (
        "field_ui.fields:field_display_overview_user",
        Map(&[
            (
                "route_name",
                Str("entity.entity_view_display_overview.user"),
            ),
            ("route_parameters", List(&[])),
            ("title", Str("Overview")),
            ("base_route", Str("entity.user.admin_form")),
            ("parent_id", Str("field_ui.fields:display_overview_user")),
            ("weight", Int(-2)),
            ("options", List(&[])),
            ("class", Str("Drupal\\Core\\Menu\\LocalTaskDefault")),
            ("provider", Str("field_ui")),
        ]),
    ),
    (
        "field_ui.fields:field_display_default_user",
        Map(&[
            ("route_name", Str("entity.entity_view_display.user.default")),
            ("route_parameters", List(&[])),
            ("title", Str("Default")),
            ("base_route", Str("entity.user.admin_form")),
            ("parent_id", Str("field_ui.fields:display_overview_user")),
            ("weight", Int(-1)),
            ("options", List(&[])),
            ("class", Str("Drupal\\Core\\Menu\\LocalTaskDefault")),
            ("provider", Str("field_ui")),
        ]),
    ),
    (
        "field_ui.fields:field_form_display_register_user",
        Map(&[
            (
                "route_name",
                Str("entity.entity_form_display.user.form_mode"),
            ),
            (
                "route_parameters",
                Map(&[("form_mode_name", Str("register"))]),
            ),
            ("title", Str("Register")),
            ("base_route", Str("entity.user.admin_form")),
            (
                "parent_id",
                Str("field_ui.fields:form_display_overview_user"),
            ),
            ("weight", Int(0)),
            ("options", List(&[])),
            ("class", Str("Drupal\\Core\\Menu\\LocalTaskDefault")),
            (
                "cache_tags",
                List(&[Str("config:entity_form_display_list")]),
            ),
            ("provider", Str("field_ui")),
        ]),
    ),
    (
        "field_ui.fields:field_display_compact_user",
        Map(&[
            (
                "route_name",
                Str("entity.entity_view_display.user.view_mode"),
            ),
            (
                "route_parameters",
                Map(&[("view_mode_name", Str("compact"))]),
            ),
            ("title", Str("Compact")),
            ("base_route", Str("entity.user.admin_form")),
            ("parent_id", Str("field_ui.fields:display_overview_user")),
            ("weight", Int(0)),
            ("options", List(&[])),
            ("class", Str("Drupal\\Core\\Menu\\LocalTaskDefault")),
            (
                "cache_tags",
                List(&[Str("config:entity_view_display_list")]),
            ),
            ("provider", Str("field_ui")),
        ]),
    ),
    (
        "field_ui.fields:field_display_full_user",
        Map(&[
            (
                "route_name",
                Str("entity.entity_view_display.user.view_mode"),
            ),
            ("route_parameters", Map(&[("view_mode_name", Str("full"))])),
            ("title", Str("User account")),
            ("base_route", Str("entity.user.admin_form")),
            ("parent_id", Str("field_ui.fields:display_overview_user")),
            ("weight", Int(1)),
            ("options", List(&[])),
            ("class", Str("Drupal\\Core\\Menu\\LocalTaskDefault")),
            (
                "cache_tags",
                List(&[Str("config:entity_view_display_list")]),
            ),
            ("provider", Str("field_ui")),
        ]),
    ),
]);

const LOCAL_TASKS_LAYOUT_BUILDER_UI: Val = Map(&[
    (
        "layout_builder_ui:layout_builder.overrides.block_content.view",
        Map(&[
            (
                "route_name",
                Str("layout_builder.overrides.block_content.view"),
            ),
            ("route_parameters", List(&[])),
            (
                "title",
                Map(&[("__translatable", Str("Layout")), ("context", Str(""))]),
            ),
            ("base_route", Str("entity.block_content.canonical")),
            ("parent_id", Null),
            ("weight", Int(15)),
            ("options", List(&[])),
            ("class", Str("Drupal\\Core\\Menu\\LocalTaskDefault")),
            ("provider", Str("layout_builder")),
            (
                "cache_contexts",
                List(&[Str("layout_builder_is_active:block_content")]),
            ),
        ]),
    ),
    (
        "layout_builder_ui:layout_builder.overrides.menu_link_content.view",
        Map(&[
            (
                "route_name",
                Str("layout_builder.overrides.menu_link_content.view"),
            ),
            ("route_parameters", List(&[])),
            (
                "title",
                Map(&[("__translatable", Str("Layout")), ("context", Str(""))]),
            ),
            ("base_route", Str("entity.menu_link_content.canonical")),
            ("parent_id", Null),
            ("weight", Int(15)),
            ("options", List(&[])),
            ("class", Str("Drupal\\Core\\Menu\\LocalTaskDefault")),
            ("provider", Str("layout_builder")),
            (
                "cache_contexts",
                List(&[Str("layout_builder_is_active:menu_link_content")]),
            ),
        ]),
    ),
    (
        "layout_builder_ui:layout_builder.overrides.node.view",
        Map(&[
            ("route_name", Str("layout_builder.overrides.node.view")),
            ("route_parameters", List(&[])),
            (
                "title",
                Map(&[("__translatable", Str("Layout")), ("context", Str(""))]),
            ),
            ("base_route", Str("entity.node.canonical")),
            ("parent_id", Null),
            ("weight", Int(15)),
            ("options", List(&[])),
            ("class", Str("Drupal\\Core\\Menu\\LocalTaskDefault")),
            ("provider", Str("layout_builder")),
            (
                "cache_contexts",
                List(&[Str("layout_builder_is_active:node")]),
            ),
        ]),
    ),
    (
        "layout_builder_ui:layout_builder.overrides.taxonomy_term.view",
        Map(&[
            (
                "route_name",
                Str("layout_builder.overrides.taxonomy_term.view"),
            ),
            ("route_parameters", List(&[])),
            (
                "title",
                Map(&[("__translatable", Str("Layout")), ("context", Str(""))]),
            ),
            ("base_route", Str("entity.taxonomy_term.canonical")),
            ("parent_id", Null),
            ("weight", Int(15)),
            ("options", List(&[])),
            ("class", Str("Drupal\\Core\\Menu\\LocalTaskDefault")),
            ("provider", Str("layout_builder")),
            (
                "cache_contexts",
                List(&[Str("layout_builder_is_active:taxonomy_term")]),
            ),
        ]),
    ),
    (
        "layout_builder_ui:layout_builder.overrides.user.view",
        Map(&[
            ("route_name", Str("layout_builder.overrides.user.view")),
            ("route_parameters", List(&[])),
            (
                "title",
                Map(&[("__translatable", Str("Layout")), ("context", Str(""))]),
            ),
            ("base_route", Str("entity.user.canonical")),
            ("parent_id", Null),
            ("weight", Int(15)),
            ("options", List(&[])),
            ("class", Str("Drupal\\Core\\Menu\\LocalTaskDefault")),
            ("provider", Str("layout_builder")),
            (
                "cache_contexts",
                List(&[Str("layout_builder_is_active:user")]),
            ),
        ]),
    ),
]);

const LOCAL_TASKS_ENTITY_VERSION_HISTORY: Val = Map(&[
    (
        "entity.version_history:block_content.version_history",
        Map(&[
            ("route_name", Str("entity.block_content.version_history")),
            ("route_parameters", List(&[])),
            (
                "title",
                Map(&[("__translatable", Str("Revisions")), ("context", Str(""))]),
            ),
            ("base_route", Str("entity.block_content.canonical")),
            ("parent_id", Null),
            ("weight", Int(20)),
            ("options", List(&[])),
            ("class", Str("Drupal\\Core\\Menu\\LocalTaskDefault")),
            ("provider", Str("system")),
        ]),
    ),
    (
        "entity.version_history:taxonomy_term.version_history",
        Map(&[
            ("route_name", Str("entity.taxonomy_term.version_history")),
            ("route_parameters", List(&[])),
            (
                "title",
                Map(&[("__translatable", Str("Revisions")), ("context", Str(""))]),
            ),
            ("base_route", Str("entity.taxonomy_term.canonical")),
            ("parent_id", Null),
            ("weight", Int(20)),
            ("options", List(&[])),
            ("class", Str("Drupal\\Core\\Menu\\LocalTaskDefault")),
            ("provider", Str("system")),
        ]),
    ),
]);

const LOCAL_TASKS_ENTITY_BUNDLE_PERMISSION_FORM: Val = Map(&[
    (
        "entity.bundle.permission_form:permissions_block_content_type",
        Map(&[
            (
                "route_name",
                Str("entity.block_content_type.entity_permissions_form"),
            ),
            ("route_parameters", List(&[])),
            (
                "title",
                Map(&[
                    ("__translatable", Str("Manage permissions")),
                    ("context", Str("")),
                ]),
            ),
            ("base_route", Str("entity.block_content_type.edit_form")),
            ("parent_id", Null),
            ("weight", Int(10)),
            ("options", List(&[])),
            ("class", Str("Drupal\\Core\\Menu\\LocalTaskDefault")),
            ("provider", Str("user")),
        ]),
    ),
    (
        "entity.bundle.permission_form:permissions_node_type",
        Map(&[
            (
                "route_name",
                Str("entity.node_type.entity_permissions_form"),
            ),
            ("route_parameters", List(&[])),
            (
                "title",
                Map(&[
                    ("__translatable", Str("Manage permissions")),
                    ("context", Str("")),
                ]),
            ),
            ("base_route", Str("entity.node_type.edit_form")),
            ("parent_id", Null),
            ("weight", Int(10)),
            ("options", List(&[])),
            ("class", Str("Drupal\\Core\\Menu\\LocalTaskDefault")),
            ("provider", Str("user")),
        ]),
    ),
    (
        "entity.bundle.permission_form:permissions_taxonomy_vocabulary",
        Map(&[
            (
                "route_name",
                Str("entity.taxonomy_vocabulary.entity_permissions_form"),
            ),
            ("route_parameters", List(&[])),
            (
                "title",
                Map(&[
                    ("__translatable", Str("Manage permissions")),
                    ("context", Str("")),
                ]),
            ),
            (
                "base_route",
                Str("entity.taxonomy_vocabulary.overview_form"),
            ),
            ("parent_id", Null),
            ("weight", Int(10)),
            ("options", List(&[])),
            ("class", Str("Drupal\\Core\\Menu\\LocalTaskDefault")),
            ("provider", Str("user")),
        ]),
    ),
]);

const LOCAL_TASKS_VIEWS_VIEW: Val = Map(&[(
    "views_view:view.files.page_1",
    Map(&[
        ("route_name", Str("view.files.page_1")),
        ("route_parameters", List(&[])),
        ("title", Str("Files")),
        ("base_route", Str("system.admin_content")),
        ("parent_id", Null),
        ("weight", Int(0)),
        ("options", List(&[])),
        ("class", Str("Drupal\\Core\\Menu\\LocalTaskDefault")),
        ("provider", Str("views")),
    ]),
)]);

const LOCAL_ACTIONS_FIELD_UI_FIELD_STORAGE_CONFIG_ADD: Val = Map(&[
    (
        "field_ui.field_storage_config_add:field_storage_config_add_block_content",
        Map(&[
            (
                "title",
                Map(&[
                    ("__translatable", Str("Create a new field")),
                    ("context", Str("")),
                ]),
            ),
            ("weight", Null),
            (
                "route_name",
                Str("field_ui.field_storage_config_add_block_content"),
            ),
            ("route_parameters", List(&[])),
            (
                "options",
                Map(&[(
                    "attributes",
                    Map(&[
                        ("class", List(&[Str("use-ajax"), Str("button")])),
                        ("data-dialog-type", Str("modal")),
                        ("data-dialog-options", Str("{\"width\":\"1100\"}")),
                    ]),
                )]),
            ),
            (
                "appears_on",
                List(&[Str("entity.block_content.field_ui_fields")]),
            ),
            ("class", Str("Drupal\\Core\\Menu\\LocalActionDefault")),
            ("provider", Str("field_ui")),
        ]),
    ),
    (
        "field_ui.field_storage_config_add:field_storage_config_reuse_block_content",
        Map(&[
            (
                "title",
                Map(&[
                    ("__translatable", Str("Re-use an existing field")),
                    ("context", Str("")),
                ]),
            ),
            ("weight", Null),
            (
                "route_name",
                Str("field_ui.field_storage_config_reuse_block_content"),
            ),
            ("route_parameters", List(&[])),
            (
                "options",
                Map(&[(
                    "attributes",
                    Map(&[
                        ("class", List(&[Str("use-ajax"), Str("button")])),
                        ("data-dialog-type", Str("modal")),
                        ("data-dialog-options", Str("{\"width\":\"1100\"}")),
                    ]),
                )]),
            ),
            (
                "appears_on",
                List(&[Str("entity.block_content.field_ui_fields")]),
            ),
            ("class", Str("Drupal\\Core\\Menu\\LocalActionDefault")),
            ("provider", Str("field_ui")),
        ]),
    ),
    (
        "field_ui.field_storage_config_add:field_storage_config_add_node",
        Map(&[
            (
                "title",
                Map(&[
                    ("__translatable", Str("Create a new field")),
                    ("context", Str("")),
                ]),
            ),
            ("weight", Null),
            ("route_name", Str("field_ui.field_storage_config_add_node")),
            ("route_parameters", List(&[])),
            (
                "options",
                Map(&[(
                    "attributes",
                    Map(&[
                        ("class", List(&[Str("use-ajax"), Str("button")])),
                        ("data-dialog-type", Str("modal")),
                        ("data-dialog-options", Str("{\"width\":\"1100\"}")),
                    ]),
                )]),
            ),
            ("appears_on", List(&[Str("entity.node.field_ui_fields")])),
            ("class", Str("Drupal\\Core\\Menu\\LocalActionDefault")),
            ("provider", Str("field_ui")),
        ]),
    ),
    (
        "field_ui.field_storage_config_add:field_storage_config_reuse_node",
        Map(&[
            (
                "title",
                Map(&[
                    ("__translatable", Str("Re-use an existing field")),
                    ("context", Str("")),
                ]),
            ),
            ("weight", Null),
            (
                "route_name",
                Str("field_ui.field_storage_config_reuse_node"),
            ),
            ("route_parameters", List(&[])),
            (
                "options",
                Map(&[(
                    "attributes",
                    Map(&[
                        ("class", List(&[Str("use-ajax"), Str("button")])),
                        ("data-dialog-type", Str("modal")),
                        ("data-dialog-options", Str("{\"width\":\"1100\"}")),
                    ]),
                )]),
            ),
            ("appears_on", List(&[Str("entity.node.field_ui_fields")])),
            ("class", Str("Drupal\\Core\\Menu\\LocalActionDefault")),
            ("provider", Str("field_ui")),
        ]),
    ),
    (
        "field_ui.field_storage_config_add:field_storage_config_add_taxonomy_term",
        Map(&[
            (
                "title",
                Map(&[
                    ("__translatable", Str("Create a new field")),
                    ("context", Str("")),
                ]),
            ),
            ("weight", Null),
            (
                "route_name",
                Str("field_ui.field_storage_config_add_taxonomy_term"),
            ),
            ("route_parameters", List(&[])),
            (
                "options",
                Map(&[(
                    "attributes",
                    Map(&[
                        ("class", List(&[Str("use-ajax"), Str("button")])),
                        ("data-dialog-type", Str("modal")),
                        ("data-dialog-options", Str("{\"width\":\"1100\"}")),
                    ]),
                )]),
            ),
            (
                "appears_on",
                List(&[Str("entity.taxonomy_term.field_ui_fields")]),
            ),
            ("class", Str("Drupal\\Core\\Menu\\LocalActionDefault")),
            ("provider", Str("field_ui")),
        ]),
    ),
    (
        "field_ui.field_storage_config_add:field_storage_config_reuse_taxonomy_term",
        Map(&[
            (
                "title",
                Map(&[
                    ("__translatable", Str("Re-use an existing field")),
                    ("context", Str("")),
                ]),
            ),
            ("weight", Null),
            (
                "route_name",
                Str("field_ui.field_storage_config_reuse_taxonomy_term"),
            ),
            ("route_parameters", List(&[])),
            (
                "options",
                Map(&[(
                    "attributes",
                    Map(&[
                        ("class", List(&[Str("use-ajax"), Str("button")])),
                        ("data-dialog-type", Str("modal")),
                        ("data-dialog-options", Str("{\"width\":\"1100\"}")),
                    ]),
                )]),
            ),
            (
                "appears_on",
                List(&[Str("entity.taxonomy_term.field_ui_fields")]),
            ),
            ("class", Str("Drupal\\Core\\Menu\\LocalActionDefault")),
            ("provider", Str("field_ui")),
        ]),
    ),
    (
        "field_ui.field_storage_config_add:field_storage_config_add_user",
        Map(&[
            (
                "title",
                Map(&[
                    ("__translatable", Str("Create a new field")),
                    ("context", Str("")),
                ]),
            ),
            ("weight", Null),
            ("route_name", Str("field_ui.field_storage_config_add_user")),
            ("route_parameters", List(&[])),
            (
                "options",
                Map(&[(
                    "attributes",
                    Map(&[
                        ("class", List(&[Str("use-ajax"), Str("button")])),
                        ("data-dialog-type", Str("modal")),
                        ("data-dialog-options", Str("{\"width\":\"1100\"}")),
                    ]),
                )]),
            ),
            ("appears_on", List(&[Str("entity.user.field_ui_fields")])),
            ("class", Str("Drupal\\Core\\Menu\\LocalActionDefault")),
            ("provider", Str("field_ui")),
        ]),
    ),
    (
        "field_ui.field_storage_config_add:field_storage_config_reuse_user",
        Map(&[
            (
                "title",
                Map(&[
                    ("__translatable", Str("Re-use an existing field")),
                    ("context", Str("")),
                ]),
            ),
            ("weight", Null),
            (
                "route_name",
                Str("field_ui.field_storage_config_reuse_user"),
            ),
            ("route_parameters", List(&[])),
            (
                "options",
                Map(&[(
                    "attributes",
                    Map(&[
                        ("class", List(&[Str("use-ajax"), Str("button")])),
                        ("data-dialog-type", Str("modal")),
                        ("data-dialog-options", Str("{\"width\":\"1100\"}")),
                    ]),
                )]),
            ),
            ("appears_on", List(&[Str("entity.user.field_ui_fields")])),
            ("class", Str("Drupal\\Core\\Menu\\LocalActionDefault")),
            ("provider", Str("field_ui")),
        ]),
    ),
]);
