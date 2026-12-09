//! The option defaults of the handlers and plugins that the add view wizard
//! writes (`defineOptions()` after `init()`). Rupal's declaration: drafted once from PHP Drupal 12.0.0-rc1
//! (`tests/fixtures/plugin_defaults.php`) and maintained here.

use rupal_php_compat::val::Val::{self, Bool, Int, List, Map, Str};

pub(crate) static PLUGIN_DEFAULTS: Val = Map(&[
    (
        "handlers",
        Map(&[
            (
                "field:node_field_data.title",
                HANDLERS_FIELD_NODE_FIELD_DATA_TITLE,
            ),
            (
                "sort:node_field_data.created",
                HANDLERS_SORT_NODE_FIELD_DATA_CREATED,
            ),
            (
                "sort:node_field_data.title",
                HANDLERS_SORT_NODE_FIELD_DATA_TITLE,
            ),
            // the `users` wizard (`tests/fixtures/users_wizard.php`).
            (
                "field:users_field_data.name",
                HANDLERS_FIELD_USERS_FIELD_DATA_NAME,
            ),
            (
                "sort:users_field_data.created",
                HANDLERS_SORT_USERS_FIELD_DATA_CREATED,
            ),
        ]),
    ),
    (
        "plugins",
        Map(&[
            ("pager:none", PLUGINS_PAGER_NONE),
            ("pager:some", PLUGINS_PAGER_SOME),
            ("pager:mini", PLUGINS_PAGER_MINI),
            ("pager:full", PLUGINS_PAGER_FULL),
            ("exposed_form:basic", PLUGINS_EXPOSED_FORM_BASIC),
            ("query:views_query", PLUGINS_QUERY_VIEWS_QUERY),
            ("access:perm", PLUGINS_ACCESS_PERM),
            ("access:none", List(&[])),
            ("cache:tag", List(&[])),
            ("cache:none", List(&[])),
            ("row:entity:node", PLUGINS_ROW_ENTITY_NODE),
            ("row:fields", PLUGINS_ROW_FIELDS),
            ("row:node_rss", PLUGINS_ROW_NODE_RSS),
            ("style:default", PLUGINS_STYLE_DEFAULT),
            ("style:html_list", PLUGINS_STYLE_HTML_LIST),
            ("style:table", PLUGINS_STYLE_TABLE),
            ("style:grid", PLUGINS_STYLE_GRID),
            ("style:grid_responsive", PLUGINS_STYLE_GRID_RESPONSIVE),
            ("style:rss", PLUGINS_STYLE_RSS),
        ]),
    ),
]);

const HANDLERS_FIELD_NODE_FIELD_DATA_TITLE: Val = Map(&[
    ("id", Str("title")),
    ("table", Str("node_field_data")),
    ("field", Str("title")),
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("label", Str("")),
    ("exclude", Bool(false)),
    (
        "alter",
        Map(&[
            ("alter_text", Bool(false)),
            ("text", Str("")),
            ("make_link", Bool(false)),
            ("path", Str("")),
            ("absolute", Bool(false)),
            ("external", Bool(false)),
            ("replace_spaces", Bool(false)),
            ("path_case", Str("none")),
            ("trim_whitespace", Bool(false)),
            ("alt", Str("")),
            ("rel", Str("")),
            ("link_class", Str("")),
            ("prefix", Str("")),
            ("suffix", Str("")),
            ("target", Str("")),
            ("nl2br", Bool(false)),
            ("max_length", Int(0)),
            ("word_boundary", Bool(true)),
            ("ellipsis", Bool(true)),
            ("more_link", Bool(false)),
            ("more_link_text", Str("")),
            ("more_link_path", Str("")),
            ("strip_tags", Bool(false)),
            ("trim", Bool(false)),
            ("preserve_tags", Str("")),
            ("html", Bool(false)),
        ]),
    ),
    ("element_type", Str("")),
    ("element_class", Str("")),
    ("element_label_type", Str("")),
    ("element_label_class", Str("")),
    ("element_label_colon", Bool(false)),
    ("element_wrapper_type", Str("")),
    ("element_wrapper_class", Str("")),
    ("element_default_classes", Bool(true)),
    ("empty", Str("")),
    ("hide_empty", Bool(false)),
    ("empty_zero", Bool(false)),
    ("hide_alter_empty", Bool(true)),
    ("click_sort_column", Str("value")),
    ("type", Str("string")),
    ("settings", Map(&[("link_to_entity", Bool(true))])),
    ("group_column", Str("value")),
    ("group_columns", List(&[])),
    ("group_rows", Bool(true)),
    ("delta_limit", Int(0)),
    ("delta_offset", Int(0)),
    ("delta_reversed", Bool(false)),
    ("delta_first_last", Bool(false)),
    ("multi_type", Str("separator")),
    ("separator", Str(", ")),
    ("field_api_classes", Bool(false)),
    ("plugin_id", Str("field")),
]);

const HANDLERS_SORT_NODE_FIELD_DATA_CREATED: Val = Map(&[
    ("id", Str("created")),
    ("table", Str("node_field_data")),
    ("field", Str("created")),
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("order", Str("ASC")),
    ("exposed", Bool(false)),
    (
        "expose",
        Map(&[("label", Str("")), ("field_identifier", Str(""))]),
    ),
    ("granularity", Str("second")),
    ("plugin_id", Str("date")),
]);

const HANDLERS_SORT_NODE_FIELD_DATA_TITLE: Val = Map(&[
    ("id", Str("title")),
    ("table", Str("node_field_data")),
    ("field", Str("title")),
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("order", Str("ASC")),
    ("exposed", Bool(false)),
    (
        "expose",
        Map(&[("label", Str("")), ("field_identifier", Str(""))]),
    ),
    ("plugin_id", Str("standard")),
]);

const PLUGINS_PAGER_NONE: Val = Map(&[("offset", Int(0)), ("items_per_page", Int(0))]);

const PLUGINS_PAGER_SOME: Val = Map(&[("items_per_page", Int(10)), ("offset", Int(0))]);

const PLUGINS_PAGER_MINI: Val = Map(&[
    ("items_per_page", Int(10)),
    ("offset", Int(0)),
    ("id", Int(0)),
    ("total_pages", Str("")),
    ("pagination_heading_level", Str("h4")),
    (
        "expose",
        Map(&[
            ("items_per_page", Bool(false)),
            ("items_per_page_label", Str("Items per page")),
            ("items_per_page_options", Str("5, 10, 25, 50")),
            ("items_per_page_options_all", Bool(false)),
            ("items_per_page_options_all_label", Str("- All -")),
            ("offset", Bool(false)),
            ("offset_label", Str("Offset")),
        ]),
    ),
    ("tags", Map(&[("previous", Str("‹‹")), ("next", Str("››"))])),
]);

const PLUGINS_PAGER_FULL: Val = Map(&[
    ("items_per_page", Int(10)),
    ("offset", Int(0)),
    ("id", Int(0)),
    ("total_pages", Str("")),
    ("pagination_heading_level", Str("h4")),
    (
        "expose",
        Map(&[
            ("items_per_page", Bool(false)),
            ("items_per_page_label", Str("Items per page")),
            ("items_per_page_options", Str("5, 10, 25, 50")),
            ("items_per_page_options_all", Bool(false)),
            ("items_per_page_options_all_label", Str("- All -")),
            ("offset", Bool(false)),
            ("offset_label", Str("Offset")),
        ]),
    ),
    (
        "tags",
        Map(&[
            ("previous", Str("‹ Previous")),
            ("next", Str("Next ›")),
            ("first", Str("« First")),
            ("last", Str("Last »")),
        ]),
    ),
    ("quantity", Int(9)),
]);

const PLUGINS_EXPOSED_FORM_BASIC: Val = Map(&[
    ("submit_button", Str("Apply")),
    ("reset_button", Bool(false)),
    ("reset_button_label", Str("Reset")),
    ("exposed_sorts_label", Str("Sort by")),
    ("expose_sort_order", Bool(true)),
    ("sort_asc_label", Str("Asc")),
    ("sort_desc_label", Str("Desc")),
]);

const PLUGINS_QUERY_VIEWS_QUERY: Val = Map(&[
    ("disable_sql_rewrite", Bool(false)),
    ("distinct", Bool(false)),
    ("replica", Bool(false)),
    ("query_comment", Str("")),
    ("query_tags", List(&[])),
]);

const PLUGINS_ACCESS_PERM: Val = Map(&[("perm", Str("access content"))]);

const PLUGINS_ROW_ENTITY_NODE: Val = Map(&[("view_mode", Str("teaser"))]);

const PLUGINS_ROW_FIELDS: Val = Map(&[
    ("inline", List(&[])),
    ("separator", Str("")),
    ("hide_empty", Bool(false)),
    ("default_field_elements", Bool(true)),
]);

const PLUGINS_ROW_NODE_RSS: Val = Map(&[("relationship", Str("none")), ("view_mode", Str("rss"))]);

const PLUGINS_STYLE_DEFAULT: Val = Map(&[
    ("grouping", List(&[])),
    ("row_class", Str("")),
    ("default_row_class", Bool(true)),
    ("uses_fields", Bool(false)),
]);

const PLUGINS_STYLE_HTML_LIST: Val = Map(&[
    ("grouping", List(&[])),
    ("row_class", Str("")),
    ("default_row_class", Bool(true)),
    ("uses_fields", Bool(false)),
    ("type", Str("ul")),
    ("class", Str("")),
    ("wrapper_class", Str("item-list")),
]);

const PLUGINS_STYLE_TABLE: Val = Map(&[
    ("grouping", List(&[])),
    ("row_class", Str("")),
    ("default_row_class", Bool(true)),
    ("uses_fields", Bool(false)),
    ("columns", List(&[])),
    ("class", Str("")),
    ("default", Str("")),
    ("info", List(&[])),
    ("override", Bool(true)),
    ("sticky", Bool(false)),
    ("order", Str("asc")),
    ("caption", Str("")),
    ("summary", Str("")),
    ("description", Str("")),
    ("empty_table", Bool(false)),
]);

const PLUGINS_STYLE_GRID: Val = Map(&[
    ("grouping", List(&[])),
    ("uses_fields", Bool(false)),
    ("columns", Str("4")),
    ("automatic_width", Bool(true)),
    ("alignment", Str("horizontal")),
    ("col_class_custom", Str("")),
    ("col_class_default", Bool(true)),
    ("row_class_custom", Str("")),
    ("row_class_default", Bool(true)),
]);

const PLUGINS_STYLE_GRID_RESPONSIVE: Val = Map(&[
    ("grouping", List(&[])),
    ("uses_fields", Bool(false)),
    ("columns", Str("4")),
    ("cell_min_width", Str("100")),
    ("grid_gutter", Str("10")),
    ("alignment", Str("horizontal")),
]);

const PLUGINS_STYLE_RSS: Val = Map(&[
    ("grouping", List(&[])),
    ("uses_fields", Bool(false)),
    ("description", Str("")),
]);
const HANDLERS_FIELD_USERS_FIELD_DATA_NAME: Val = Map(&[
    ("id", Str("name")),
    ("table", Str("users_field_data")),
    ("field", Str("name")),
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("label", Str("")),
    ("exclude", Bool(false)),
    (
        "alter",
        Map(&[
            ("alter_text", Bool(false)),
            ("text", Str("")),
            ("make_link", Bool(false)),
            ("path", Str("")),
            ("absolute", Bool(false)),
            ("external", Bool(false)),
            ("replace_spaces", Bool(false)),
            ("path_case", Str("none")),
            ("trim_whitespace", Bool(false)),
            ("alt", Str("")),
            ("rel", Str("")),
            ("link_class", Str("")),
            ("prefix", Str("")),
            ("suffix", Str("")),
            ("target", Str("")),
            ("nl2br", Bool(false)),
            ("max_length", Int(0)),
            ("word_boundary", Bool(true)),
            ("ellipsis", Bool(true)),
            ("more_link", Bool(false)),
            ("more_link_text", Str("")),
            ("more_link_path", Str("")),
            ("strip_tags", Bool(false)),
            ("trim", Bool(false)),
            ("preserve_tags", Str("")),
            ("html", Bool(false)),
        ]),
    ),
    ("element_type", Str("")),
    ("element_class", Str("")),
    ("element_label_type", Str("")),
    ("element_label_class", Str("")),
    ("element_label_colon", Bool(false)),
    ("element_wrapper_type", Str("")),
    ("element_wrapper_class", Str("")),
    ("element_default_classes", Bool(true)),
    ("empty", Str("")),
    ("hide_empty", Bool(false)),
    ("empty_zero", Bool(false)),
    ("hide_alter_empty", Bool(true)),
    ("click_sort_column", Str("value")),
    ("type", Str("user_name")),
    ("settings", List(&[])),
    ("group_column", Str("value")),
    ("group_columns", List(&[])),
    ("group_rows", Bool(true)),
    ("delta_limit", Int(0)),
    ("delta_offset", Int(0)),
    ("delta_reversed", Bool(false)),
    ("delta_first_last", Bool(false)),
    ("multi_type", Str("separator")),
    ("separator", Str(", ")),
    ("field_api_classes", Bool(false)),
    ("plugin_id", Str("field")),
]);

const HANDLERS_SORT_USERS_FIELD_DATA_CREATED: Val = Map(&[
    ("id", Str("created")),
    ("table", Str("users_field_data")),
    ("field", Str("created")),
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("order", Str("ASC")),
    ("exposed", Bool(false)),
    (
        "expose",
        Map(&[("label", Str("")), ("field_identifier", Str(""))]),
    ),
    ("granularity", Str("second")),
    ("plugin_id", Str("date")),
]);
