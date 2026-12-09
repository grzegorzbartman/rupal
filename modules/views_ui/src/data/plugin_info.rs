//! The display plugin metadata of the Views UI sections (per plugin type:
//! ID, title, display types, base tables, options and their defaults).
//! Rupal's declaration: drafted once from PHP Drupal
//! 12.0.0-rc1 (standard profile; `tests/fixtures/plugin_info.php`) and
//! maintained here.

use rupal_php_compat::val::Val::{self, Bool, Int, List, Map, Null, Str};

pub(crate) static PLUGIN_INFO: Val = Map(&[
    ("access", ACCESS),
    ("cache", CACHE),
    ("exposed_form", EXPOSED_FORM),
    ("pager", PAGER),
    ("query", QUERY),
    ("row", ROW),
    ("style", STYLE),
    ("display", DISPLAY),
]);

const ACCESS: Val = List(&[
    Map(&[
        ("id", Str("role")),
        ("title", Str("Role")),
        ("display_types", Null),
        ("base", List(&[])),
        ("no_ui", Bool(false)),
        ("uses_options", Bool(true)),
        ("options", Map(&[("role", List(&[]))])),
        (
            "definition",
            Map(&[("role", Map(&[("default", List(&[]))]))]),
        ),
    ]),
    Map(&[
        ("id", Str("perm")),
        ("title", Str("Permission")),
        ("display_types", Null),
        ("base", List(&[])),
        ("no_ui", Bool(false)),
        ("uses_options", Bool(true)),
        ("options", Map(&[("perm", Str("access content"))])),
        (
            "definition",
            Map(&[("perm", Map(&[("default", Str("access content"))]))]),
        ),
    ]),
    Map(&[
        ("id", Str("none")),
        ("title", Str("Unrestricted")),
        ("display_types", Null),
        ("base", List(&[])),
        ("no_ui", Bool(false)),
        ("uses_options", Bool(false)),
        ("options", List(&[])),
        ("definition", List(&[])),
    ]),
]);

const CACHE: Val = List(&[
    Map(&[
        ("id", Str("time")),
        ("title", Str("Time-based")),
        ("display_types", Null),
        ("base", List(&[])),
        ("no_ui", Bool(false)),
        ("uses_options", Bool(true)),
        (
            "options",
            Map(&[
                ("results_lifespan", Int(3600)),
                ("results_lifespan_custom", Int(0)),
                ("output_lifespan", Int(3600)),
                ("output_lifespan_custom", Int(0)),
            ]),
        ),
        (
            "definition",
            Map(&[
                ("results_lifespan", Map(&[("default", Int(3600))])),
                ("results_lifespan_custom", Map(&[("default", Int(0))])),
                ("output_lifespan", Map(&[("default", Int(3600))])),
                ("output_lifespan_custom", Map(&[("default", Int(0))])),
            ]),
        ),
    ]),
    Map(&[
        ("id", Str("none")),
        ("title", Str("None")),
        ("display_types", Null),
        ("base", List(&[])),
        ("no_ui", Bool(false)),
        ("uses_options", Bool(false)),
        ("options", List(&[])),
        ("definition", List(&[])),
    ]),
    Map(&[
        ("id", Str("tag")),
        ("title", Str("Tag based")),
        ("display_types", Null),
        ("base", List(&[])),
        ("no_ui", Bool(false)),
        ("uses_options", Bool(false)),
        ("options", List(&[])),
        ("definition", List(&[])),
    ]),
]);

const EXPOSED_FORM: Val = List(&[
    Map(&[
        ("id", Str("input_required")),
        ("title", Str("Input required")),
        ("display_types", Null),
        ("base", List(&[])),
        ("no_ui", Bool(false)),
        ("uses_options", Bool(true)),
        (
            "options",
            Map(&[
                ("submit_button", Str("Apply")),
                ("reset_button", Bool(false)),
                ("reset_button_label", Str("Reset")),
                ("exposed_sorts_label", Str("Sort by")),
                ("expose_sort_order", Bool(true)),
                ("sort_asc_label", Str("Asc")),
                ("sort_desc_label", Str("Desc")),
                (
                    "text_input_required",
                    Str("Select any filter and click on Apply to see results"),
                ),
                ("text_input_required_format", Null),
            ]),
        ),
        (
            "definition",
            Map(&[
                ("submit_button", Map(&[("default", Str("Apply"))])),
                ("reset_button", Map(&[("default", Bool(false))])),
                ("reset_button_label", Map(&[("default", Str("Reset"))])),
                ("exposed_sorts_label", Map(&[("default", Str("Sort by"))])),
                ("expose_sort_order", Map(&[("default", Bool(true))])),
                ("sort_asc_label", Map(&[("default", Str("Asc"))])),
                ("sort_desc_label", Map(&[("default", Str("Desc"))])),
                (
                    "text_input_required",
                    Map(&[(
                        "default",
                        Str("Select any filter and click on Apply to see results"),
                    )]),
                ),
                ("text_input_required_format", Map(&[("default", Null)])),
            ]),
        ),
    ]),
    Map(&[
        ("id", Str("basic")),
        ("title", Str("Basic")),
        ("display_types", Null),
        ("base", List(&[])),
        ("no_ui", Bool(false)),
        ("uses_options", Bool(true)),
        (
            "options",
            Map(&[
                ("submit_button", Str("Apply")),
                ("reset_button", Bool(false)),
                ("reset_button_label", Str("Reset")),
                ("exposed_sorts_label", Str("Sort by")),
                ("expose_sort_order", Bool(true)),
                ("sort_asc_label", Str("Asc")),
                ("sort_desc_label", Str("Desc")),
            ]),
        ),
        (
            "definition",
            Map(&[
                ("submit_button", Map(&[("default", Str("Apply"))])),
                ("reset_button", Map(&[("default", Bool(false))])),
                ("reset_button_label", Map(&[("default", Str("Reset"))])),
                ("exposed_sorts_label", Map(&[("default", Str("Sort by"))])),
                ("expose_sort_order", Map(&[("default", Bool(true))])),
                ("sort_asc_label", Map(&[("default", Str("Asc"))])),
                ("sort_desc_label", Map(&[("default", Str("Desc"))])),
            ]),
        ),
    ]),
]);

const PAGER: Val = List(&[
    Map(&[
        ("id", Str("full")),
        ("title", Str("Paged output, full pager")),
        ("display_types", Null),
        ("base", List(&[])),
        ("no_ui", Bool(false)),
        ("uses_options", Bool(true)),
        (
            "options",
            Map(&[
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
            ]),
        ),
        (
            "definition",
            Map(&[
                ("items_per_page", Map(&[("default", Int(10))])),
                ("offset", Map(&[("default", Int(0))])),
                ("id", Map(&[("default", Int(0))])),
                ("total_pages", Map(&[("default", Str(""))])),
                ("pagination_heading_level", Map(&[("default", Str("h4"))])),
                (
                    "expose",
                    Map(&[(
                        "contains",
                        Map(&[
                            ("items_per_page", Map(&[("default", Bool(false))])),
                            (
                                "items_per_page_label",
                                Map(&[("default", Str("Items per page"))]),
                            ),
                            (
                                "items_per_page_options",
                                Map(&[("default", Str("5, 10, 25, 50"))]),
                            ),
                            (
                                "items_per_page_options_all",
                                Map(&[("default", Bool(false))]),
                            ),
                            (
                                "items_per_page_options_all_label",
                                Map(&[("default", Str("- All -"))]),
                            ),
                            ("offset", Map(&[("default", Bool(false))])),
                            ("offset_label", Map(&[("default", Str("Offset"))])),
                        ]),
                    )]),
                ),
                (
                    "tags",
                    Map(&[(
                        "contains",
                        Map(&[
                            ("previous", Map(&[("default", Str("‹ Previous"))])),
                            ("next", Map(&[("default", Str("Next ›"))])),
                            ("first", Map(&[("default", Str("« First"))])),
                            ("last", Map(&[("default", Str("Last »"))])),
                        ]),
                    )]),
                ),
                ("quantity", Map(&[("default", Int(9))])),
            ]),
        ),
    ]),
    Map(&[
        ("id", Str("some")),
        ("title", Str("Display a specified number of items")),
        ("display_types", List(&[Str("basic")])),
        ("base", List(&[])),
        ("no_ui", Bool(false)),
        ("uses_options", Bool(true)),
        (
            "options",
            Map(&[("items_per_page", Int(10)), ("offset", Int(0))]),
        ),
        (
            "definition",
            Map(&[
                ("items_per_page", Map(&[("default", Int(10))])),
                ("offset", Map(&[("default", Int(0))])),
            ]),
        ),
    ]),
    Map(&[
        ("id", Str("none")),
        ("title", Str("Display all items")),
        ("display_types", List(&[Str("basic")])),
        ("base", List(&[])),
        ("no_ui", Bool(false)),
        ("uses_options", Bool(true)),
        (
            "options",
            Map(&[("offset", Int(0)), ("items_per_page", Int(0))]),
        ),
        (
            "definition",
            Map(&[("offset", Map(&[("default", Int(0))]))]),
        ),
    ]),
    Map(&[
        ("id", Str("mini")),
        ("title", Str("Paged output, mini pager")),
        ("display_types", Null),
        ("base", List(&[])),
        ("no_ui", Bool(false)),
        ("uses_options", Bool(true)),
        (
            "options",
            Map(&[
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
            ]),
        ),
        (
            "definition",
            Map(&[
                ("items_per_page", Map(&[("default", Int(10))])),
                ("offset", Map(&[("default", Int(0))])),
                ("id", Map(&[("default", Int(0))])),
                ("total_pages", Map(&[("default", Str(""))])),
                ("pagination_heading_level", Map(&[("default", Str("h4"))])),
                (
                    "expose",
                    Map(&[(
                        "contains",
                        Map(&[
                            ("items_per_page", Map(&[("default", Bool(false))])),
                            (
                                "items_per_page_label",
                                Map(&[("default", Str("Items per page"))]),
                            ),
                            (
                                "items_per_page_options",
                                Map(&[("default", Str("5, 10, 25, 50"))]),
                            ),
                            (
                                "items_per_page_options_all",
                                Map(&[("default", Bool(false))]),
                            ),
                            (
                                "items_per_page_options_all_label",
                                Map(&[("default", Str("- All -"))]),
                            ),
                            ("offset", Map(&[("default", Bool(false))])),
                            ("offset_label", Map(&[("default", Str("Offset"))])),
                        ]),
                    )]),
                ),
                (
                    "tags",
                    Map(&[(
                        "contains",
                        Map(&[
                            ("previous", Map(&[("default", Str("‹‹"))])),
                            ("next", Map(&[("default", Str("››"))])),
                        ]),
                    )]),
                ),
            ]),
        ),
    ]),
]);

const QUERY: Val = List(&[Map(&[
    ("id", Str("views_query")),
    ("title", Str("SQL Query")),
    ("display_types", Null),
    ("base", Null),
    ("no_ui", Bool(false)),
    ("uses_options", Bool(false)),
    (
        "options",
        Map(&[
            ("disable_sql_rewrite", Bool(false)),
            ("distinct", Bool(false)),
            ("replica", Bool(false)),
            ("query_comment", Str("")),
            ("query_tags", List(&[])),
        ]),
    ),
    (
        "definition",
        Map(&[
            ("disable_sql_rewrite", Map(&[("default", Bool(false))])),
            ("distinct", Map(&[("default", Bool(false))])),
            ("replica", Map(&[("default", Bool(false))])),
            ("query_comment", Map(&[("default", Str(""))])),
            ("query_tags", Map(&[("default", List(&[]))])),
        ]),
    ),
])]);

const ROW: Val = List(&[
    Map(&[
        ("id", Str("node_rss")),
        ("title", Str("Content")),
        ("display_types", List(&[Str("feed")])),
        ("base", List(&[Str("node_field_data")])),
        ("no_ui", Bool(false)),
        ("uses_options", Bool(true)),
        (
            "options",
            Map(&[("relationship", Str("none")), ("view_mode", Str("rss"))]),
        ),
        (
            "definition",
            Map(&[
                ("relationship", Map(&[("default", Str("none"))])),
                ("view_mode", Map(&[("default", Str("rss"))])),
            ]),
        ),
    ]),
    Map(&[
        ("id", Str("entity:node")),
        ("title", Str("Content view mode")),
        ("display_types", List(&[Str("normal")])),
        ("base", List(&[Str("node_field_data")])),
        ("no_ui", Bool(false)),
        ("uses_options", Bool(true)),
        ("options", Map(&[("view_mode", Str("teaser"))])),
        (
            "definition",
            Map(&[
                ("relationship", Map(&[("default", Str("none"))])),
                ("view_mode", Map(&[("default", Str("teaser"))])),
            ]),
        ),
    ]),
    Map(&[
        ("id", Str("entity:user")),
        ("title", Str("User view mode")),
        ("display_types", List(&[Str("normal")])),
        ("base", List(&[Str("users_field_data")])),
        ("no_ui", Bool(false)),
        ("uses_options", Bool(true)),
        ("options", Map(&[("view_mode", Str("full"))])),
        (
            "definition",
            Map(&[
                ("relationship", Map(&[("default", Str("none"))])),
                ("view_mode", Map(&[("default", Str("full"))])),
            ]),
        ),
    ]),
    Map(&[
        ("id", Str("rss_fields")),
        ("title", Str("Fields")),
        ("display_types", List(&[Str("feed")])),
        ("base", List(&[])),
        ("no_ui", Bool(false)),
        ("uses_options", Bool(true)),
        (
            "options",
            Map(&[
                ("title_field", Str("")),
                ("link_field", Str("")),
                ("description_field", Str("")),
                ("creator_field", Str("")),
                ("date_field", Str("")),
                (
                    "guid_field_options",
                    Map(&[
                        ("guid_field", Str("")),
                        ("guid_field_is_permalink", Bool(true)),
                    ]),
                ),
            ]),
        ),
        (
            "definition",
            Map(&[
                ("title_field", Map(&[("default", Str(""))])),
                ("link_field", Map(&[("default", Str(""))])),
                ("description_field", Map(&[("default", Str(""))])),
                ("creator_field", Map(&[("default", Str(""))])),
                ("date_field", Map(&[("default", Str(""))])),
                (
                    "guid_field_options",
                    Map(&[(
                        "contains",
                        Map(&[
                            ("guid_field", Map(&[("default", Str(""))])),
                            ("guid_field_is_permalink", Map(&[("default", Bool(true))])),
                        ]),
                    )]),
                ),
            ]),
        ),
    ]),
    Map(&[
        ("id", Str("entity:block_content")),
        ("title", Str("Content block view mode")),
        ("display_types", List(&[Str("normal")])),
        ("base", List(&[Str("block_content_field_data")])),
        ("no_ui", Bool(false)),
        ("uses_options", Bool(true)),
        ("options", Map(&[("view_mode", Str("default"))])),
        (
            "definition",
            Map(&[
                ("relationship", Map(&[("default", Str("none"))])),
                ("view_mode", Map(&[("default", Str("default"))])),
            ]),
        ),
    ]),
    Map(&[
        ("id", Str("entity:file")),
        ("title", Str("File view mode")),
        ("display_types", List(&[Str("normal")])),
        ("base", List(&[Str("file_managed")])),
        ("no_ui", Bool(false)),
        ("uses_options", Bool(true)),
        ("options", Map(&[("view_mode", Str("default"))])),
        (
            "definition",
            Map(&[
                ("relationship", Map(&[("default", Str("none"))])),
                ("view_mode", Map(&[("default", Str("default"))])),
            ]),
        ),
    ]),
    Map(&[
        ("id", Str("entity:menu_link_content")),
        ("title", Str("Custom menu link view mode")),
        ("display_types", List(&[Str("normal")])),
        ("base", List(&[Str("menu_link_content_data")])),
        ("no_ui", Bool(false)),
        ("uses_options", Bool(true)),
        ("options", Map(&[("view_mode", Str("default"))])),
        (
            "definition",
            Map(&[
                ("relationship", Map(&[("default", Str("none"))])),
                ("view_mode", Map(&[("default", Str("default"))])),
            ]),
        ),
    ]),
    Map(&[
        ("id", Str("entity:path_alias")),
        ("title", Str("URL alias view mode")),
        ("display_types", List(&[Str("normal")])),
        ("base", List(&[Str("path_alias")])),
        ("no_ui", Bool(false)),
        ("uses_options", Bool(true)),
        ("options", Map(&[("view_mode", Str("default"))])),
        (
            "definition",
            Map(&[
                ("relationship", Map(&[("default", Str("none"))])),
                ("view_mode", Map(&[("default", Str("default"))])),
            ]),
        ),
    ]),
    Map(&[
        ("id", Str("entity:taxonomy_term")),
        ("title", Str("Taxonomy term view mode")),
        ("display_types", List(&[Str("normal")])),
        ("base", List(&[Str("taxonomy_term_field_data")])),
        ("no_ui", Bool(false)),
        ("uses_options", Bool(true)),
        ("options", Map(&[("view_mode", Str("default"))])),
        (
            "definition",
            Map(&[
                ("relationship", Map(&[("default", Str("none"))])),
                ("view_mode", Map(&[("default", Str("default"))])),
            ]),
        ),
    ]),
    Map(&[
        ("id", Str("fields")),
        ("title", Str("Fields")),
        ("display_types", List(&[Str("normal")])),
        ("base", List(&[])),
        ("no_ui", Bool(false)),
        ("uses_options", Bool(true)),
        (
            "options",
            Map(&[
                ("inline", List(&[])),
                ("separator", Str("")),
                ("hide_empty", Bool(false)),
                ("default_field_elements", Bool(true)),
            ]),
        ),
        (
            "definition",
            Map(&[
                ("inline", Map(&[("default", List(&[]))])),
                ("separator", Map(&[("default", Str(""))])),
                ("hide_empty", Map(&[("default", Bool(false))])),
                ("default_field_elements", Map(&[("default", Bool(true))])),
            ]),
        ),
    ]),
    Map(&[
        ("id", Str("opml_fields")),
        ("title", Str("OPML fields")),
        ("display_types", List(&[Str("feed")])),
        ("base", List(&[])),
        ("no_ui", Bool(false)),
        ("uses_options", Bool(true)),
        (
            "options",
            Map(&[
                ("text_field", Str("")),
                ("created_field", Str("")),
                ("type_field", Str("")),
                ("description_field", Str("")),
                ("html_url_field", Str("")),
                ("language_field", Str("")),
                ("xml_url_field", Str("")),
                ("url_field", Str("")),
            ]),
        ),
        (
            "definition",
            Map(&[
                ("text_field", Map(&[("default", Str(""))])),
                ("created_field", Map(&[("default", Str(""))])),
                ("type_field", Map(&[("default", Str(""))])),
                ("description_field", Map(&[("default", Str(""))])),
                ("html_url_field", Map(&[("default", Str(""))])),
                ("language_field", Map(&[("default", Str(""))])),
                ("xml_url_field", Map(&[("default", Str(""))])),
                ("url_field", Map(&[("default", Str(""))])),
            ]),
        ),
    ]),
    Map(&[
        ("id", Str("entity_reference")),
        ("title", Str("Entity Reference inline fields")),
        ("display_types", List(&[Str("entity_reference")])),
        ("base", List(&[])),
        ("no_ui", Bool(false)),
        ("uses_options", Bool(true)),
        (
            "options",
            Map(&[
                ("inline", List(&[])),
                ("separator", Str("-")),
                ("hide_empty", Bool(false)),
                ("default_field_elements", Bool(true)),
            ]),
        ),
        (
            "definition",
            Map(&[
                ("inline", Map(&[("default", List(&[]))])),
                ("separator", Map(&[("default", Str("-"))])),
                ("hide_empty", Map(&[("default", Bool(false))])),
                ("default_field_elements", Map(&[("default", Bool(true))])),
            ]),
        ),
    ]),
]);

const STYLE: Val = List(&[
    Map(&[
        ("id", Str("unformatted_summary")),
        ("title", Str("Unformatted")),
        ("display_types", List(&[Str("summary")])),
        ("base", List(&[])),
        ("no_ui", Bool(false)),
        ("uses_options", Bool(true)),
        (
            "options",
            Map(&[
                ("grouping", List(&[])),
                ("uses_fields", Bool(false)),
                ("base_path", Str("")),
                ("count", Bool(true)),
                ("override", Bool(false)),
                ("items_per_page", Int(25)),
                ("inline", Bool(false)),
                ("separator", Str("")),
            ]),
        ),
        (
            "definition",
            Map(&[
                ("grouping", Map(&[("default", List(&[]))])),
                ("uses_fields", Map(&[("default", Bool(false))])),
                ("base_path", Map(&[("default", Str(""))])),
                ("count", Map(&[("default", Bool(true))])),
                ("override", Map(&[("default", Bool(false))])),
                ("items_per_page", Map(&[("default", Int(25))])),
                ("inline", Map(&[("default", Bool(false))])),
                ("separator", Map(&[("default", Str(""))])),
            ]),
        ),
    ]),
    Map(&[
        ("id", Str("grid")),
        ("title", Str("Grid")),
        ("display_types", List(&[Str("normal")])),
        ("base", List(&[])),
        ("no_ui", Bool(false)),
        ("uses_options", Bool(true)),
        (
            "options",
            Map(&[
                ("grouping", List(&[])),
                ("uses_fields", Bool(false)),
                ("columns", Str("4")),
                ("automatic_width", Bool(true)),
                ("alignment", Str("horizontal")),
                ("col_class_custom", Str("")),
                ("col_class_default", Bool(true)),
                ("row_class_custom", Str("")),
                ("row_class_default", Bool(true)),
            ]),
        ),
        (
            "definition",
            Map(&[
                ("grouping", Map(&[("default", List(&[]))])),
                ("uses_fields", Map(&[("default", Bool(false))])),
                ("columns", Map(&[("default", Str("4"))])),
                ("automatic_width", Map(&[("default", Bool(true))])),
                ("alignment", Map(&[("default", Str("horizontal"))])),
                ("col_class_custom", Map(&[("default", Str(""))])),
                ("col_class_default", Map(&[("default", Bool(true))])),
                ("row_class_custom", Map(&[("default", Str(""))])),
                ("row_class_default", Map(&[("default", Bool(true))])),
            ]),
        ),
    ]),
    Map(&[
        ("id", Str("grid_responsive")),
        ("title", Str("Responsive Grid")),
        ("display_types", List(&[Str("normal")])),
        ("base", List(&[])),
        ("no_ui", Bool(false)),
        ("uses_options", Bool(true)),
        (
            "options",
            Map(&[
                ("grouping", List(&[])),
                ("uses_fields", Bool(false)),
                ("columns", Str("4")),
                ("cell_min_width", Str("100")),
                ("grid_gutter", Str("10")),
                ("alignment", Str("horizontal")),
            ]),
        ),
        (
            "definition",
            Map(&[
                ("grouping", Map(&[("default", List(&[]))])),
                ("uses_fields", Map(&[("default", Bool(false))])),
                ("columns", Map(&[("default", Str("4"))])),
                ("cell_min_width", Map(&[("default", Str("100"))])),
                ("grid_gutter", Map(&[("default", Str("10"))])),
                ("alignment", Map(&[("default", Str("horizontal"))])),
            ]),
        ),
    ]),
    Map(&[
        ("id", Str("rss")),
        ("title", Str("RSS Feed")),
        ("display_types", List(&[Str("feed")])),
        ("base", List(&[])),
        ("no_ui", Bool(false)),
        ("uses_options", Bool(true)),
        (
            "options",
            Map(&[
                ("grouping", List(&[])),
                ("uses_fields", Bool(false)),
                ("description", Str("")),
            ]),
        ),
        (
            "definition",
            Map(&[
                ("grouping", Map(&[("default", List(&[]))])),
                ("uses_fields", Map(&[("default", Bool(false))])),
                ("description", Map(&[("default", Str(""))])),
            ]),
        ),
    ]),
    Map(&[
        ("id", Str("entity_reference")),
        ("title", Str("Entity Reference list")),
        ("display_types", List(&[Str("entity_reference")])),
        ("base", List(&[])),
        ("no_ui", Bool(false)),
        ("uses_options", Bool(true)),
        (
            "options",
            Map(&[
                ("grouping", List(&[])),
                ("uses_fields", Bool(false)),
                ("search_fields", List(&[])),
            ]),
        ),
        (
            "definition",
            Map(&[
                ("grouping", Map(&[("default", List(&[]))])),
                ("uses_fields", Map(&[("default", Bool(false))])),
                ("search_fields", Map(&[("default", List(&[]))])),
            ]),
        ),
    ]),
    Map(&[
        ("id", Str("default")),
        ("title", Str("Unformatted list")),
        ("display_types", List(&[Str("normal")])),
        ("base", List(&[])),
        ("no_ui", Bool(false)),
        ("uses_options", Bool(true)),
        (
            "options",
            Map(&[
                ("grouping", List(&[])),
                ("row_class", Str("")),
                ("default_row_class", Bool(true)),
                ("uses_fields", Bool(false)),
            ]),
        ),
        (
            "definition",
            Map(&[
                ("grouping", Map(&[("default", List(&[]))])),
                ("row_class", Map(&[("default", Str(""))])),
                ("default_row_class", Map(&[("default", Bool(true))])),
                ("uses_fields", Map(&[("default", Bool(false))])),
            ]),
        ),
    ]),
    Map(&[
        ("id", Str("html_list")),
        ("title", Str("HTML List")),
        ("display_types", List(&[Str("normal")])),
        ("base", List(&[])),
        ("no_ui", Bool(false)),
        ("uses_options", Bool(true)),
        (
            "options",
            Map(&[
                ("grouping", List(&[])),
                ("row_class", Str("")),
                ("default_row_class", Bool(true)),
                ("uses_fields", Bool(false)),
                ("type", Str("ul")),
                ("class", Str("")),
                ("wrapper_class", Str("item-list")),
            ]),
        ),
        (
            "definition",
            Map(&[
                ("grouping", Map(&[("default", List(&[]))])),
                ("row_class", Map(&[("default", Str(""))])),
                ("default_row_class", Map(&[("default", Bool(true))])),
                ("uses_fields", Map(&[("default", Bool(false))])),
                ("type", Map(&[("default", Str("ul"))])),
                ("class", Map(&[("default", Str(""))])),
                ("wrapper_class", Map(&[("default", Str("item-list"))])),
            ]),
        ),
    ]),
    Map(&[
        ("id", Str("table")),
        ("title", Str("Table")),
        ("display_types", List(&[Str("normal")])),
        ("base", List(&[])),
        ("no_ui", Bool(false)),
        ("uses_options", Bool(true)),
        (
            "options",
            Map(&[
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
            ]),
        ),
        (
            "definition",
            Map(&[
                ("grouping", Map(&[("default", List(&[]))])),
                ("row_class", Map(&[("default", Str(""))])),
                ("default_row_class", Map(&[("default", Bool(true))])),
                ("uses_fields", Map(&[("default", Bool(false))])),
                ("columns", Map(&[("default", List(&[]))])),
                ("class", Map(&[("default", Str(""))])),
                ("default", Map(&[("default", Str(""))])),
                ("info", Map(&[("default", List(&[]))])),
                ("override", Map(&[("default", Bool(true))])),
                ("sticky", Map(&[("default", Bool(false))])),
                ("order", Map(&[("default", Str("asc"))])),
                ("caption", Map(&[("default", Str(""))])),
                ("summary", Map(&[("default", Str(""))])),
                ("description", Map(&[("default", Str(""))])),
                ("empty_table", Map(&[("default", Bool(false))])),
            ]),
        ),
    ]),
    Map(&[
        ("id", Str("opml")),
        ("title", Str("OPML Feed")),
        ("display_types", List(&[Str("feed")])),
        ("base", List(&[])),
        ("no_ui", Bool(false)),
        ("uses_options", Bool(true)),
        (
            "options",
            Map(&[("grouping", List(&[])), ("uses_fields", Bool(false))]),
        ),
        (
            "definition",
            Map(&[
                ("grouping", Map(&[("default", List(&[]))])),
                ("uses_fields", Map(&[("default", Bool(false))])),
            ]),
        ),
    ]),
    Map(&[
        ("id", Str("default_summary")),
        ("title", Str("List")),
        ("display_types", List(&[Str("summary")])),
        ("base", List(&[])),
        ("no_ui", Bool(false)),
        ("uses_options", Bool(true)),
        (
            "options",
            Map(&[
                ("grouping", List(&[])),
                ("uses_fields", Bool(false)),
                ("base_path", Str("")),
                ("count", Bool(true)),
                ("override", Bool(false)),
                ("items_per_page", Int(25)),
            ]),
        ),
        (
            "definition",
            Map(&[
                ("grouping", Map(&[("default", List(&[]))])),
                ("uses_fields", Map(&[("default", Bool(false))])),
                ("base_path", Map(&[("default", Str(""))])),
                ("count", Map(&[("default", Bool(true))])),
                ("override", Map(&[("default", Bool(false))])),
                ("items_per_page", Map(&[("default", Int(25))])),
            ]),
        ),
    ]),
]);

const DISPLAY: Val = List(&[
    Map(&[
        ("id", Str("entity_reference")),
        ("title", Str("Entity Reference")),
        ("display_types", Null),
        ("base", List(&[])),
        ("no_ui", Bool(false)),
    ]),
    Map(&[
        ("id", Str("attachment")),
        ("title", Str("Attachment")),
        ("display_types", Null),
        ("base", List(&[])),
        ("no_ui", Bool(false)),
    ]),
    Map(&[
        ("id", Str("page")),
        ("title", Str("Page")),
        ("display_types", Null),
        ("base", List(&[])),
        ("no_ui", Bool(false)),
    ]),
    Map(&[
        ("id", Str("block")),
        ("title", Str("Block")),
        ("display_types", Null),
        ("base", List(&[])),
        ("no_ui", Bool(false)),
    ]),
    Map(&[
        ("id", Str("default")),
        ("title", Str("Default")),
        ("display_types", Null),
        ("base", List(&[])),
        ("no_ui", Bool(true)),
    ]),
    Map(&[
        ("id", Str("feed")),
        ("title", Str("Feed")),
        ("display_types", Null),
        ("base", List(&[])),
        ("no_ui", Bool(false)),
    ]),
    Map(&[
        ("id", Str("embed")),
        ("title", Str("Embed")),
        ("display_types", Null),
        ("base", List(&[])),
        ("no_ui", Bool(false)),
    ]),
]);
