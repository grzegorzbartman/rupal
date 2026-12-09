//! The options forms of the ported handler plugins as form templates
//! (`form_tpl.rs`): per handler type and plugin, the option `defaults` and
//! the `form`. Rupal's declaration: drafted once from
//! PHP Drupal 12.0.0-rc1's forms (standard profile + the article type;
//! `tests/fixtures/options_forms.{php,py}`) and maintained here.

use rupal_php_compat::val::Val::{self, Bool, Int, List, Map, Str};

pub(crate) static OPTIONS_FORMS: Val = Map(&[
    (
        "handlers",
        Map(&[
            (
                "argument",
                Map(&[(
                    "node_nid",
                    Map(&[
                        ("defaults", HANDLERS_ARGUMENT_NODE_NID_DEFAULTS),
                        ("form", HANDLERS_ARGUMENT_NODE_NID_FORM),
                    ]),
                )]),
            ),
            (
                "area",
                Map(&[
                    (
                        "text_custom",
                        Map(&[
                            ("defaults", HANDLERS_AREA_TEXT_CUSTOM_DEFAULTS),
                            ("form", HANDLERS_AREA_TEXT_CUSTOM_FORM),
                        ]),
                    ),
                    (
                        "result",
                        Map(&[
                            ("defaults", HANDLERS_AREA_RESULT_DEFAULTS),
                            ("form", HANDLERS_AREA_RESULT_FORM),
                        ]),
                    ),
                ]),
            ),
        ]),
    ),
    (
        "plugins",
        Map(&[
            (
                "argument_default",
                Map(&[
                    (
                        "node_changed",
                        Map(&[("defaults", List(&[])), ("form", List(&[]))]),
                    ),
                    (
                        "node_created",
                        Map(&[("defaults", List(&[])), ("form", List(&[]))]),
                    ),
                    ("node", Map(&[("defaults", List(&[])), ("form", List(&[]))])),
                    (
                        "taxonomy_tid",
                        Map(&[
                            ("defaults", PLUGINS_ARGUMENT_DEFAULT_TAXONOMY_TID_DEFAULTS),
                            ("form", PLUGINS_ARGUMENT_DEFAULT_TAXONOMY_TID_FORM),
                        ]),
                    ),
                    (
                        "user",
                        Map(&[
                            ("defaults", PLUGINS_ARGUMENT_DEFAULT_USER_DEFAULTS),
                            ("form", PLUGINS_ARGUMENT_DEFAULT_USER_FORM),
                        ]),
                    ),
                    (
                        "current_user",
                        Map(&[("defaults", List(&[])), ("form", List(&[]))]),
                    ),
                    (
                        "fixed",
                        Map(&[
                            ("defaults", PLUGINS_ARGUMENT_DEFAULT_FIXED_DEFAULTS),
                            ("form", PLUGINS_ARGUMENT_DEFAULT_FIXED_FORM),
                        ]),
                    ),
                    ("date", Map(&[("defaults", List(&[])), ("form", List(&[]))])),
                    (
                        "query_parameter",
                        Map(&[
                            (
                                "defaults",
                                PLUGINS_ARGUMENT_DEFAULT_QUERY_PARAMETER_DEFAULTS,
                            ),
                            ("form", PLUGINS_ARGUMENT_DEFAULT_QUERY_PARAMETER_FORM),
                        ]),
                    ),
                    (
                        "raw",
                        Map(&[
                            ("defaults", PLUGINS_ARGUMENT_DEFAULT_RAW_DEFAULTS),
                            ("form", PLUGINS_ARGUMENT_DEFAULT_RAW_FORM),
                        ]),
                    ),
                ]),
            ),
            (
                "argument_validator",
                Map(&[
                    (
                        "taxonomy_term_name",
                        Map(&[
                            (
                                "defaults",
                                PLUGINS_ARGUMENT_VALIDATOR_TAXONOMY_TERM_NAME_DEFAULTS,
                            ),
                            ("form", PLUGINS_ARGUMENT_VALIDATOR_TAXONOMY_TERM_NAME_FORM),
                        ]),
                    ),
                    (
                        "user_name",
                        Map(&[
                            ("defaults", PLUGINS_ARGUMENT_VALIDATOR_USER_NAME_DEFAULTS),
                            ("form", PLUGINS_ARGUMENT_VALIDATOR_USER_NAME_FORM),
                        ]),
                    ),
                    (
                        "entity:block",
                        Map(&[
                            ("defaults", PLUGINS_ARGUMENT_VALIDATOR_ENTITY_BLOCK_DEFAULTS),
                            ("form", PLUGINS_ARGUMENT_VALIDATOR_ENTITY_BLOCK_FORM),
                        ]),
                    ),
                    (
                        "entity:block_content",
                        Map(&[
                            (
                                "defaults",
                                PLUGINS_ARGUMENT_VALIDATOR_ENTITY_BLOCK_CONTENT_DEFAULTS,
                            ),
                            ("form", PLUGINS_ARGUMENT_VALIDATOR_ENTITY_BLOCK_CONTENT_FORM),
                        ]),
                    ),
                    (
                        "entity:block_content_type",
                        Map(&[
                            (
                                "defaults",
                                PLUGINS_ARGUMENT_VALIDATOR_ENTITY_BLOCK_CONTENT_TYPE_DEFAULTS,
                            ),
                            (
                                "form",
                                PLUGINS_ARGUMENT_VALIDATOR_ENTITY_BLOCK_CONTENT_TYPE_FORM,
                            ),
                        ]),
                    ),
                    (
                        "entity:editor",
                        Map(&[
                            (
                                "defaults",
                                PLUGINS_ARGUMENT_VALIDATOR_ENTITY_EDITOR_DEFAULTS,
                            ),
                            ("form", PLUGINS_ARGUMENT_VALIDATOR_ENTITY_EDITOR_FORM),
                        ]),
                    ),
                    (
                        "entity:field_storage_config",
                        Map(&[
                            (
                                "defaults",
                                PLUGINS_ARGUMENT_VALIDATOR_ENTITY_FIELD_STORAGE_CONFIG_DEFAULTS,
                            ),
                            (
                                "form",
                                PLUGINS_ARGUMENT_VALIDATOR_ENTITY_FIELD_STORAGE_CONFIG_FORM,
                            ),
                        ]),
                    ),
                    (
                        "entity:field_config",
                        Map(&[
                            (
                                "defaults",
                                PLUGINS_ARGUMENT_VALIDATOR_ENTITY_FIELD_CONFIG_DEFAULTS,
                            ),
                            ("form", PLUGINS_ARGUMENT_VALIDATOR_ENTITY_FIELD_CONFIG_FORM),
                        ]),
                    ),
                    (
                        "entity:file",
                        Map(&[
                            ("defaults", PLUGINS_ARGUMENT_VALIDATOR_ENTITY_FILE_DEFAULTS),
                            ("form", PLUGINS_ARGUMENT_VALIDATOR_ENTITY_FILE_FORM),
                        ]),
                    ),
                    (
                        "entity:filter_format",
                        Map(&[
                            (
                                "defaults",
                                PLUGINS_ARGUMENT_VALIDATOR_ENTITY_FILTER_FORMAT_DEFAULTS,
                            ),
                            ("form", PLUGINS_ARGUMENT_VALIDATOR_ENTITY_FILTER_FORMAT_FORM),
                        ]),
                    ),
                    (
                        "entity:image_style",
                        Map(&[
                            (
                                "defaults",
                                PLUGINS_ARGUMENT_VALIDATOR_ENTITY_IMAGE_STYLE_DEFAULTS,
                            ),
                            ("form", PLUGINS_ARGUMENT_VALIDATOR_ENTITY_IMAGE_STYLE_FORM),
                        ]),
                    ),
                    (
                        "entity:menu_link_content",
                        Map(&[
                            (
                                "defaults",
                                PLUGINS_ARGUMENT_VALIDATOR_ENTITY_MENU_LINK_CONTENT_DEFAULTS,
                            ),
                            (
                                "form",
                                PLUGINS_ARGUMENT_VALIDATOR_ENTITY_MENU_LINK_CONTENT_FORM,
                            ),
                        ]),
                    ),
                    (
                        "entity:node",
                        Map(&[
                            ("defaults", PLUGINS_ARGUMENT_VALIDATOR_ENTITY_NODE_DEFAULTS),
                            ("form", PLUGINS_ARGUMENT_VALIDATOR_ENTITY_NODE_FORM),
                        ]),
                    ),
                    (
                        "entity:node_type",
                        Map(&[
                            (
                                "defaults",
                                PLUGINS_ARGUMENT_VALIDATOR_ENTITY_NODE_TYPE_DEFAULTS,
                            ),
                            ("form", PLUGINS_ARGUMENT_VALIDATOR_ENTITY_NODE_TYPE_FORM),
                        ]),
                    ),
                    (
                        "entity:path_alias",
                        Map(&[
                            (
                                "defaults",
                                PLUGINS_ARGUMENT_VALIDATOR_ENTITY_PATH_ALIAS_DEFAULTS,
                            ),
                            ("form", PLUGINS_ARGUMENT_VALIDATOR_ENTITY_PATH_ALIAS_FORM),
                        ]),
                    ),
                    (
                        "entity:action",
                        Map(&[
                            (
                                "defaults",
                                PLUGINS_ARGUMENT_VALIDATOR_ENTITY_ACTION_DEFAULTS,
                            ),
                            ("form", PLUGINS_ARGUMENT_VALIDATOR_ENTITY_ACTION_FORM),
                        ]),
                    ),
                    (
                        "entity:menu",
                        Map(&[
                            ("defaults", PLUGINS_ARGUMENT_VALIDATOR_ENTITY_MENU_DEFAULTS),
                            ("form", PLUGINS_ARGUMENT_VALIDATOR_ENTITY_MENU_FORM),
                        ]),
                    ),
                    (
                        "entity:taxonomy_vocabulary",
                        Map(&[
                            (
                                "defaults",
                                PLUGINS_ARGUMENT_VALIDATOR_ENTITY_TAXONOMY_VOCABULARY_DEFAULTS,
                            ),
                            (
                                "form",
                                PLUGINS_ARGUMENT_VALIDATOR_ENTITY_TAXONOMY_VOCABULARY_FORM,
                            ),
                        ]),
                    ),
                    (
                        "entity:taxonomy_term",
                        Map(&[
                            (
                                "defaults",
                                PLUGINS_ARGUMENT_VALIDATOR_ENTITY_TAXONOMY_TERM_DEFAULTS,
                            ),
                            ("form", PLUGINS_ARGUMENT_VALIDATOR_ENTITY_TAXONOMY_TERM_FORM),
                        ]),
                    ),
                    (
                        "entity:user_role",
                        Map(&[
                            (
                                "defaults",
                                PLUGINS_ARGUMENT_VALIDATOR_ENTITY_USER_ROLE_DEFAULTS,
                            ),
                            ("form", PLUGINS_ARGUMENT_VALIDATOR_ENTITY_USER_ROLE_FORM),
                        ]),
                    ),
                    (
                        "entity:user",
                        Map(&[
                            ("defaults", PLUGINS_ARGUMENT_VALIDATOR_ENTITY_USER_DEFAULTS),
                            ("form", PLUGINS_ARGUMENT_VALIDATOR_ENTITY_USER_FORM),
                        ]),
                    ),
                    (
                        "entity:view",
                        Map(&[
                            ("defaults", PLUGINS_ARGUMENT_VALIDATOR_ENTITY_VIEW_DEFAULTS),
                            ("form", PLUGINS_ARGUMENT_VALIDATOR_ENTITY_VIEW_FORM),
                        ]),
                    ),
                    (
                        "entity:design_token",
                        Map(&[
                            (
                                "defaults",
                                PLUGINS_ARGUMENT_VALIDATOR_ENTITY_DESIGN_TOKEN_DEFAULTS,
                            ),
                            ("form", PLUGINS_ARGUMENT_VALIDATOR_ENTITY_DESIGN_TOKEN_FORM),
                        ]),
                    ),
                    (
                        "entity:base_field_override",
                        Map(&[
                            (
                                "defaults",
                                PLUGINS_ARGUMENT_VALIDATOR_ENTITY_BASE_FIELD_OVERRIDE_DEFAULTS,
                            ),
                            (
                                "form",
                                PLUGINS_ARGUMENT_VALIDATOR_ENTITY_BASE_FIELD_OVERRIDE_FORM,
                            ),
                        ]),
                    ),
                    (
                        "entity:entity_view_mode",
                        Map(&[
                            (
                                "defaults",
                                PLUGINS_ARGUMENT_VALIDATOR_ENTITY_ENTITY_VIEW_MODE_DEFAULTS,
                            ),
                            (
                                "form",
                                PLUGINS_ARGUMENT_VALIDATOR_ENTITY_ENTITY_VIEW_MODE_FORM,
                            ),
                        ]),
                    ),
                    (
                        "entity:entity_form_display",
                        Map(&[
                            (
                                "defaults",
                                PLUGINS_ARGUMENT_VALIDATOR_ENTITY_ENTITY_FORM_DISPLAY_DEFAULTS,
                            ),
                            (
                                "form",
                                PLUGINS_ARGUMENT_VALIDATOR_ENTITY_ENTITY_FORM_DISPLAY_FORM,
                            ),
                        ]),
                    ),
                    (
                        "entity:entity_view_display",
                        Map(&[
                            (
                                "defaults",
                                PLUGINS_ARGUMENT_VALIDATOR_ENTITY_ENTITY_VIEW_DISPLAY_DEFAULTS,
                            ),
                            (
                                "form",
                                PLUGINS_ARGUMENT_VALIDATOR_ENTITY_ENTITY_VIEW_DISPLAY_FORM,
                            ),
                        ]),
                    ),
                    (
                        "entity:entity_form_mode",
                        Map(&[
                            (
                                "defaults",
                                PLUGINS_ARGUMENT_VALIDATOR_ENTITY_ENTITY_FORM_MODE_DEFAULTS,
                            ),
                            (
                                "form",
                                PLUGINS_ARGUMENT_VALIDATOR_ENTITY_ENTITY_FORM_MODE_FORM,
                            ),
                        ]),
                    ),
                    (
                        "entity:date_format",
                        Map(&[
                            (
                                "defaults",
                                PLUGINS_ARGUMENT_VALIDATOR_ENTITY_DATE_FORMAT_DEFAULTS,
                            ),
                            ("form", PLUGINS_ARGUMENT_VALIDATOR_ENTITY_DATE_FORMAT_FORM),
                        ]),
                    ),
                    (
                        "numeric",
                        Map(&[("defaults", List(&[])), ("form", List(&[]))]),
                    ),
                    ("none", Map(&[("defaults", List(&[])), ("form", List(&[]))])),
                ]),
            ),
            (
                "style",
                Map(&[
                    (
                        "unformatted_summary",
                        Map(&[
                            ("defaults", PLUGINS_STYLE_UNFORMATTED_SUMMARY_DEFAULTS),
                            ("form", PLUGINS_STYLE_UNFORMATTED_SUMMARY_FORM),
                        ]),
                    ),
                    (
                        "default_summary",
                        Map(&[
                            ("defaults", PLUGINS_STYLE_DEFAULT_SUMMARY_DEFAULTS),
                            ("form", PLUGINS_STYLE_DEFAULT_SUMMARY_FORM),
                        ]),
                    ),
                ]),
            ),
        ]),
    ),
]);

const HANDLERS_ARGUMENT_NODE_NID_DEFAULTS: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("default_action", Str("ignore")),
    (
        "exception",
        Map(&[
            ("value", Str("all")),
            ("title_enable", Bool(false)),
            ("title", Str("All")),
        ]),
    ),
    ("title_enable", Bool(false)),
    ("title", Str("")),
    ("default_argument_type", Str("fixed")),
    ("default_argument_options", List(&[])),
    ("summary_options", List(&[])),
    (
        "summary",
        Map(&[
            ("sort_order", Str("asc")),
            ("number_of_records", Int(0)),
            ("format", Str("default_summary")),
        ]),
    ),
    ("specify_validation", Bool(false)),
    (
        "validate",
        Map(&[("type", Str("none")), ("fail", Str("not found"))]),
    ),
    ("validate_options", List(&[])),
    ("break_phrase", Bool(false)),
    ("not", Bool(false)),
]);

const HANDLERS_ARGUMENT_NODE_NID_FORM: Val = Map(&[
    (
        "#pre_render",
        List(&[
            List(&[
                Str("Drupal\\node\\Plugin\\views\\argument\\Nid"),
                Str("preRenderAddFieldsetMarkup"),
            ]),
            List(&[
                Str("Drupal\\node\\Plugin\\views\\argument\\Nid"),
                Str("preRenderAddFieldsetMarkup"),
            ]),
            List(&[
                Str("Drupal\\node\\Plugin\\views\\argument\\Nid"),
                Str("preRenderMoveArgumentOptions"),
            ]),
        ]),
    ),
    (
        "fieldsets",
        Map(&[
            ("#type", Str("value")),
            ("#value", List(&[Str("more"), Str("admin_label")])),
        ]),
    ),
    (
        "admin_label",
        Map(&[
            ("#type", Str("details")),
            ("#title", Map(&[("$t", Str("Administrative title"))])),
            ("#weight", Int(150)),
            (
                "admin_label",
                Map(&[
                    ("#type", Str("textfield")),
                    ("#title", Map(&[("$t", Str("Administrative title"))])),
                    (
                        "#description",
                        Map(&[(
                            "$t",
                            Str(
                                "This title will be displayed on the views edit page instead of the default one. This might be useful if you have the same item twice.",
                            ),
                        )]),
                    ),
                    ("#default_value", Map(&[("$v", Str("opt.admin_label"))])),
                    ("#parents", List(&[Str("options"), Str("admin_label")])),
                ]),
            ),
        ]),
    ),
    (
        "more",
        Map(&[
            ("#type", Str("details")),
            ("#title", Map(&[("$t", Str("More"))])),
            ("#weight", Int(200)),
            ("#optional", Bool(true)),
        ]),
    ),
    (
        "description",
        Map(&[
            (
                "#markup",
                Map(&[(
                    "$t",
                    Str("The contextual filter values are provided by the URL."),
                )]),
            ),
            ("#theme_wrappers", List(&[Str("container")])),
            (
                "#attributes",
                Map(&[("class", List(&[Str("description")]))]),
            ),
        ]),
    ),
    (
        "no_argument",
        Map(&[
            ("#type", Str("details")),
            (
                "#title",
                Map(&[(
                    "$t",
                    Str("When the filter value is <em>NOT</em> in the URL"),
                )]),
            ),
            ("#open", Bool(true)),
            (
                "clearfix",
                Map(&[
                    ("#weight", Int(1000)),
                    ("#markup", Str("<div class=\"clearfix\"></div>")),
                ]),
            ),
        ]),
    ),
    (
        "default_action",
        Map(&[
            ("#title", Map(&[("$t", Str("Default actions"))])),
            ("#title_display", Str("invisible")),
            ("#type", Str("radios")),
            (
                "#process",
                List(&[Str(
                    "Drupal\\node\\Plugin\\views\\argument\\Nid::processContainerRadios",
                )]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.default_action"))])),
            ("#fieldset", Str("no_argument")),
            (
                "#options",
                Map(&[
                    (
                        "ignore",
                        Map(&[("$t", Str("Display all results for the specified field"))]),
                    ),
                    ("default", Map(&[("$t", Str("Provide default value"))])),
                    ("not found", Map(&[("$t", Str("Show \"Page not found\""))])),
                    ("summary", Map(&[("$t", Str("Display a summary"))])),
                    (
                        "empty",
                        Map(&[("$t", Str("Display contents of \"No results found\""))]),
                    ),
                    (
                        "access denied",
                        Map(&[("$t", Str("Display \"Access Denied\""))]),
                    ),
                ]),
            ),
        ]),
    ),
    (
        "exception",
        Map(&[
            ("#type", Str("details")),
            ("#title", Map(&[("$t", Str("Exceptions"))])),
            ("#fieldset", Str("no_argument")),
            (
                "value",
                Map(&[
                    ("#type", Str("textfield")),
                    ("#title", Map(&[("$t", Str("Exception value"))])),
                    ("#size", Int(20)),
                    ("#default_value", Map(&[("$v", Str("opt.exception.value"))])),
                    (
                        "#description",
                        Map(&[(
                            "$t",
                            Str(
                                "If this value is received, the filter will be ignored; i.e, \"all values\"",
                            ),
                        )]),
                    ),
                ]),
            ),
            (
                "title_enable",
                Map(&[
                    ("#type", Str("checkbox")),
                    ("#title", Map(&[("$t", Str("Override title"))])),
                    (
                        "#default_value",
                        Map(&[("$v", Str("opt.exception.title_enable"))]),
                    ),
                ]),
            ),
            (
                "title",
                Map(&[
                    ("#type", Str("textfield")),
                    ("#title", Map(&[("$t", Str("Override title"))])),
                    ("#title_display", Str("invisible")),
                    ("#size", Int(20)),
                    ("#default_value", Map(&[("$v", Str("opt.exception.title"))])),
                    (
                        "#description",
                        Map(&[(
                            "$t",
                            Str(
                                "Override the view and other argument titles. You may use Twig syntax in this field as well as the \"arguments\" and \"raw_arguments\" arrays.",
                            ),
                        )]),
                    ),
                    (
                        "#states",
                        Map(&[(
                            "visible",
                            Map(&[(
                                ":input[name=\"options[exception][title_enable]\"]",
                                Map(&[("checked", Bool(true))]),
                            )]),
                        )]),
                    ),
                ]),
            ),
        ]),
    ),
    (
        "default_argument_type",
        Map(&[
            (
                "#prefix",
                Str("<div id=\"edit-options-default-argument-type-wrapper\">"),
            ),
            ("#suffix", Str("</div>")),
            ("#type", Str("select")),
            ("#id", Str("edit-options-default-argument-type")),
            ("#title", Map(&[("$t", Str("Type"))])),
            (
                "#default_value",
                Map(&[("$v", Str("opt.default_argument_type"))]),
            ),
            (
                "#states",
                Map(&[(
                    "visible",
                    Map(&[(
                        ":input[name=\"options[default_action]\"]",
                        Map(&[("value", Str("default"))]),
                    )]),
                )]),
            ),
            ("#argument_option", Str("default")),
            (
                "#options",
                Map(&[
                    ("node", Map(&[("$t", Str("Content ID from URL"))])),
                    ("date", Map(&[("$t", Str("Current date"))])),
                    (
                        "node_changed",
                        Map(&[("$t", Str("Current node 'changed' time"))]),
                    ),
                    (
                        "node_created",
                        Map(&[("$t", Str("Current node 'created' time"))]),
                    ),
                    ("fixed", Map(&[("$t", Str("Fixed"))])),
                    ("query_parameter", Map(&[("$t", Str("Query parameter"))])),
                    ("raw", Map(&[("$t", Str("Raw value from URL"))])),
                    (
                        "taxonomy_tid",
                        Map(&[("$t", Str("Taxonomy term ID from URL"))]),
                    ),
                    (
                        "current_user",
                        Map(&[("$t", Str("User ID from logged in user"))]),
                    ),
                    ("user", Map(&[("$t", Str("User ID from route context"))])),
                ]),
            ),
        ]),
    ),
    (
        "argument_default",
        Map(&[
            ("#argument_option", Str("default")),
            (
                "node_changed",
                Map(&[
                    (
                        "#prefix",
                        Str(
                            "<div id=\"edit-options-argument-default-options-node_changed-wrapper\">",
                        ),
                    ),
                    ("#suffix", Str("</div>")),
                    (
                        "#id",
                        Str("edit-options-argument-default-options-node_changed"),
                    ),
                    ("#type", Str("item")),
                    ("#input", Bool(true)),
                    (
                        "#states",
                        Map(&[(
                            "visible",
                            Map(&[
                                (
                                    ":input[name=\"options[default_action]\"]",
                                    Map(&[("value", Str("default"))]),
                                ),
                                (
                                    ":input[name=\"options[default_argument_type]\"]",
                                    Map(&[("value", Str("node_changed"))]),
                                ),
                            ]),
                        )]),
                    ),
                    ("#default_value", List(&[])),
                ]),
            ),
            (
                "node_created",
                Map(&[
                    (
                        "#prefix",
                        Str(
                            "<div id=\"edit-options-argument-default-options-node_created-wrapper\">",
                        ),
                    ),
                    ("#suffix", Str("</div>")),
                    (
                        "#id",
                        Str("edit-options-argument-default-options-node_created"),
                    ),
                    ("#type", Str("item")),
                    ("#input", Bool(true)),
                    (
                        "#states",
                        Map(&[(
                            "visible",
                            Map(&[
                                (
                                    ":input[name=\"options[default_action]\"]",
                                    Map(&[("value", Str("default"))]),
                                ),
                                (
                                    ":input[name=\"options[default_argument_type]\"]",
                                    Map(&[("value", Str("node_created"))]),
                                ),
                            ]),
                        )]),
                    ),
                    ("#default_value", List(&[])),
                ]),
            ),
            (
                "node",
                Map(&[
                    (
                        "#prefix",
                        Str("<div id=\"edit-options-argument-default-options-node-wrapper\">"),
                    ),
                    ("#suffix", Str("</div>")),
                    ("#id", Str("edit-options-argument-default-options-node")),
                    ("#type", Str("item")),
                    ("#input", Bool(true)),
                    (
                        "#states",
                        Map(&[(
                            "visible",
                            Map(&[
                                (
                                    ":input[name=\"options[default_action]\"]",
                                    Map(&[("value", Str("default"))]),
                                ),
                                (
                                    ":input[name=\"options[default_argument_type]\"]",
                                    Map(&[("value", Str("node"))]),
                                ),
                            ]),
                        )]),
                    ),
                    ("#default_value", List(&[])),
                ]),
            ),
            (
                "taxonomy_tid",
                Map(&[
                    (
                        "#prefix",
                        Str(
                            "<div id=\"edit-options-argument-default-options-taxonomy_tid-wrapper\">",
                        ),
                    ),
                    ("#suffix", Str("</div>")),
                    (
                        "#id",
                        Str("edit-options-argument-default-options-taxonomy_tid"),
                    ),
                    ("#type", Str("item")),
                    ("#input", Bool(true)),
                    (
                        "#states",
                        Map(&[(
                            "visible",
                            Map(&[
                                (
                                    ":input[name=\"options[default_action]\"]",
                                    Map(&[("value", Str("default"))]),
                                ),
                                (
                                    ":input[name=\"options[default_argument_type]\"]",
                                    Map(&[("value", Str("taxonomy_tid"))]),
                                ),
                            ]),
                        )]),
                    ),
                    ("#default_value", List(&[])),
                    (
                        "term_page",
                        Map(&[
                            ("#type", Str("checkbox")),
                            (
                                "#title",
                                Map(&[("$t", Str("Load default filter from term page"))]),
                            ),
                            ("#default_value", Bool(true)),
                        ]),
                    ),
                    (
                        "node",
                        Map(&[
                            ("#type", Str("checkbox")),
                            (
                                "#title",
                                Map(&[(
                                    "$t",
                                    Str(
                                        "Load default filter from node page, that's good for related taxonomy blocks",
                                    ),
                                )]),
                            ),
                            ("#default_value", Bool(false)),
                        ]),
                    ),
                    (
                        "limit",
                        Map(&[
                            ("#type", Str("checkbox")),
                            ("#title", Map(&[("$t", Str("Limit terms by vocabulary"))])),
                            ("#default_value", Bool(false)),
                            (
                                "#states",
                                Map(&[(
                                    "visible",
                                    Map(&[(
                                        ":input[name=\"options[argument_default][taxonomy_tid][node]\"]",
                                        Map(&[("checked", Bool(true))]),
                                    )]),
                                )]),
                            ),
                        ]),
                    ),
                    (
                        "vids",
                        Map(&[
                            ("#type", Str("checkboxes")),
                            ("#title", Map(&[("$t", Str("Vocabularies"))])),
                            ("#options", List(&[])),
                            ("#default_value", List(&[])),
                            (
                                "#states",
                                Map(&[(
                                    "visible",
                                    Map(&[
                                        (
                                            ":input[name=\"options[argument_default][taxonomy_tid][limit]\"]",
                                            Map(&[("checked", Bool(true))]),
                                        ),
                                        (
                                            ":input[name=\"options[argument_default][taxonomy_tid][node]\"]",
                                            Map(&[("checked", Bool(true))]),
                                        ),
                                    ]),
                                )]),
                            ),
                        ]),
                    ),
                    (
                        "anyall",
                        Map(&[
                            ("#type", Str("radios")),
                            ("#title", Map(&[("$t", Str("Multiple-value handling"))])),
                            ("#default_value", Str(",")),
                            (
                                "#options",
                                Map(&[
                                    (
                                        ",",
                                        Map(&[("$t", Str("Filter to items that share all terms"))]),
                                    ),
                                    (
                                        "+",
                                        Map(&[("$t", Str("Filter to items that share any term"))]),
                                    ),
                                ]),
                            ),
                            (
                                "#states",
                                Map(&[(
                                    "visible",
                                    Map(&[(
                                        ":input[name=\"options[argument_default][taxonomy_tid][node]\"]",
                                        Map(&[("checked", Bool(true))]),
                                    )]),
                                )]),
                            ),
                        ]),
                    ),
                ]),
            ),
            (
                "user",
                Map(&[
                    (
                        "#prefix",
                        Str("<div id=\"edit-options-argument-default-options-user-wrapper\">"),
                    ),
                    ("#suffix", Str("</div>")),
                    ("#id", Str("edit-options-argument-default-options-user")),
                    ("#type", Str("item")),
                    ("#input", Bool(true)),
                    (
                        "#states",
                        Map(&[(
                            "visible",
                            Map(&[
                                (
                                    ":input[name=\"options[default_action]\"]",
                                    Map(&[("value", Str("default"))]),
                                ),
                                (
                                    ":input[name=\"options[default_argument_type]\"]",
                                    Map(&[("value", Str("user"))]),
                                ),
                            ]),
                        )]),
                    ),
                    ("#default_value", List(&[])),
                    (
                        "user",
                        Map(&[
                            ("#type", Str("checkbox")),
                            (
                                "#title",
                                Map(&[("$t", Str("Also look for a node and use the node author"))]),
                            ),
                            ("#default_value", Str("")),
                        ]),
                    ),
                ]),
            ),
            (
                "current_user",
                Map(&[
                    (
                        "#prefix",
                        Str(
                            "<div id=\"edit-options-argument-default-options-current_user-wrapper\">",
                        ),
                    ),
                    ("#suffix", Str("</div>")),
                    (
                        "#id",
                        Str("edit-options-argument-default-options-current_user"),
                    ),
                    ("#type", Str("item")),
                    ("#input", Bool(true)),
                    (
                        "#states",
                        Map(&[(
                            "visible",
                            Map(&[
                                (
                                    ":input[name=\"options[default_action]\"]",
                                    Map(&[("value", Str("default"))]),
                                ),
                                (
                                    ":input[name=\"options[default_argument_type]\"]",
                                    Map(&[("value", Str("current_user"))]),
                                ),
                            ]),
                        )]),
                    ),
                    ("#default_value", List(&[])),
                ]),
            ),
            (
                "fixed",
                Map(&[
                    (
                        "#prefix",
                        Str("<div id=\"edit-options-argument-default-options-fixed-wrapper\">"),
                    ),
                    ("#suffix", Str("</div>")),
                    ("#id", Str("edit-options-argument-default-options-fixed")),
                    ("#type", Str("item")),
                    ("#input", Bool(true)),
                    (
                        "#states",
                        Map(&[(
                            "visible",
                            Map(&[
                                (
                                    ":input[name=\"options[default_action]\"]",
                                    Map(&[("value", Str("default"))]),
                                ),
                                (
                                    ":input[name=\"options[default_argument_type]\"]",
                                    Map(&[("value", Str("fixed"))]),
                                ),
                            ]),
                        )]),
                    ),
                    ("#default_value", List(&[])),
                    (
                        "argument",
                        Map(&[
                            ("#type", Str("textfield")),
                            ("#title", Map(&[("$t", Str("Fixed value"))])),
                            ("#default_value", Str("")),
                        ]),
                    ),
                ]),
            ),
            (
                "date",
                Map(&[
                    (
                        "#prefix",
                        Str("<div id=\"edit-options-argument-default-options-date-wrapper\">"),
                    ),
                    ("#suffix", Str("</div>")),
                    ("#id", Str("edit-options-argument-default-options-date")),
                    ("#type", Str("item")),
                    ("#input", Bool(true)),
                    (
                        "#states",
                        Map(&[(
                            "visible",
                            Map(&[
                                (
                                    ":input[name=\"options[default_action]\"]",
                                    Map(&[("value", Str("default"))]),
                                ),
                                (
                                    ":input[name=\"options[default_argument_type]\"]",
                                    Map(&[("value", Str("date"))]),
                                ),
                            ]),
                        )]),
                    ),
                    ("#default_value", List(&[])),
                ]),
            ),
            (
                "query_parameter",
                Map(&[
                    (
                        "#prefix",
                        Str(
                            "<div id=\"edit-options-argument-default-options-query_parameter-wrapper\">",
                        ),
                    ),
                    ("#suffix", Str("</div>")),
                    (
                        "#id",
                        Str("edit-options-argument-default-options-query_parameter"),
                    ),
                    ("#type", Str("item")),
                    ("#input", Bool(true)),
                    (
                        "#states",
                        Map(&[(
                            "visible",
                            Map(&[
                                (
                                    ":input[name=\"options[default_action]\"]",
                                    Map(&[("value", Str("default"))]),
                                ),
                                (
                                    ":input[name=\"options[default_argument_type]\"]",
                                    Map(&[("value", Str("query_parameter"))]),
                                ),
                            ]),
                        )]),
                    ),
                    ("#default_value", List(&[])),
                    (
                        "query_param",
                        Map(&[
                            ("#type", Str("textfield")),
                            ("#title", Map(&[("$t", Str("Query parameter"))])),
                            (
                                "#description",
                                Map(&[("$t", Str("The query parameter to use."))]),
                            ),
                            ("#default_value", Str("")),
                        ]),
                    ),
                    (
                        "fallback",
                        Map(&[
                            ("#type", Str("textfield")),
                            ("#title", Map(&[("$t", Str("Fallback value"))])),
                            (
                                "#description",
                                Map(&[(
                                    "$t",
                                    Str(
                                        "The fallback value to use when the above query parameter is not present.",
                                    ),
                                )]),
                            ),
                            ("#default_value", Str("")),
                        ]),
                    ),
                    (
                        "multiple",
                        Map(&[
                            ("#type", Str("radios")),
                            ("#title", Map(&[("$t", Str("Multiple values"))])),
                            (
                                "#description",
                                Map(&[(
                                    "$t",
                                    Str(
                                        "Conjunction to use when handling multiple values. E.g. \"?value[0]=a&value[1]=b\".",
                                    ),
                                )]),
                            ),
                            ("#default_value", Str("and")),
                            (
                                "#options",
                                Map(&[
                                    ("and", Map(&[("$t", Str("AND"))])),
                                    ("or", Map(&[("$t", Str("OR"))])),
                                ]),
                            ),
                        ]),
                    ),
                ]),
            ),
            (
                "raw",
                Map(&[
                    (
                        "#prefix",
                        Str("<div id=\"edit-options-argument-default-options-raw-wrapper\">"),
                    ),
                    ("#suffix", Str("</div>")),
                    ("#id", Str("edit-options-argument-default-options-raw")),
                    ("#type", Str("item")),
                    ("#input", Bool(true)),
                    (
                        "#states",
                        Map(&[(
                            "visible",
                            Map(&[
                                (
                                    ":input[name=\"options[default_action]\"]",
                                    Map(&[("value", Str("default"))]),
                                ),
                                (
                                    ":input[name=\"options[default_argument_type]\"]",
                                    Map(&[("value", Str("raw"))]),
                                ),
                            ]),
                        )]),
                    ),
                    ("#default_value", List(&[])),
                    (
                        "index",
                        Map(&[
                            ("#type", Str("select")),
                            ("#title", Map(&[("$t", Str("Path component"))])),
                            ("#default_value", Str("")),
                            (
                                "#options",
                                List(&[
                                    Int(1),
                                    Int(2),
                                    Int(3),
                                    Int(4),
                                    Int(5),
                                    Int(6),
                                    Int(7),
                                    Int(8),
                                    Int(9),
                                    Int(10),
                                ]),
                            ),
                            (
                                "#description",
                                Map(&[(
                                    "$t",
                                    Str(
                                        "The numbering starts from 1, e.g. on the page admin/structure/types, the 3rd path component is \"types\".",
                                    ),
                                )]),
                            ),
                        ]),
                    ),
                    (
                        "use_alias",
                        Map(&[
                            ("#type", Str("checkbox")),
                            ("#title", Map(&[("$t", Str("Use path alias"))])),
                            ("#default_value", Bool(false)),
                            (
                                "#description",
                                Map(&[("$t", Str("Use path alias instead of internal path."))]),
                            ),
                        ]),
                    ),
                ]),
            ),
        ]),
    ),
    (
        "summary",
        Map(&[
            ("#argument_option", Str("summary")),
            (
                "sort_order",
                Map(&[
                    ("#type", Str("radios")),
                    ("#title", Map(&[("$t", Str("Sort order"))])),
                    (
                        "#options",
                        Map(&[
                            ("asc", Map(&[("$t", Str("Ascending"))])),
                            ("desc", Map(&[("$t", Str("Descending"))])),
                        ]),
                    ),
                    (
                        "#default_value",
                        Map(&[("$v", Str("opt.summary.sort_order"))]),
                    ),
                    (
                        "#states",
                        Map(&[(
                            "visible",
                            Map(&[(
                                ":input[name=\"options[default_action]\"]",
                                Map(&[("value", Str("summary"))]),
                            )]),
                        )]),
                    ),
                ]),
            ),
            (
                "number_of_records",
                Map(&[
                    ("#type", Str("radios")),
                    ("#title", Map(&[("$t", Str("Sort by"))])),
                    (
                        "#default_value",
                        Map(&[("$v", Str("opt.summary.number_of_records"))]),
                    ),
                    (
                        "#options",
                        List(&[
                            Map(&[("$t", Str("Numerical"))]),
                            Map(&[("$t", Str("Number of records"))]),
                        ]),
                    ),
                    (
                        "#states",
                        Map(&[(
                            "visible",
                            Map(&[(
                                ":input[name=\"options[default_action]\"]",
                                Map(&[("value", Str("summary"))]),
                            )]),
                        )]),
                    ),
                ]),
            ),
            (
                "format",
                Map(&[
                    ("#type", Str("radios")),
                    ("#title", Map(&[("$t", Str("Format"))])),
                    (
                        "#options",
                        Map(&[
                            ("unformatted_summary", Map(&[("$t", Str("Unformatted"))])),
                            ("default_summary", Map(&[("$t", Str("List"))])),
                        ]),
                    ),
                    ("#default_value", Map(&[("$v", Str("opt.summary.format"))])),
                    (
                        "#states",
                        Map(&[(
                            "visible",
                            Map(&[(
                                ":input[name=\"options[default_action]\"]",
                                Map(&[("value", Str("summary"))]),
                            )]),
                        )]),
                    ),
                ]),
            ),
            (
                "options",
                Map(&[
                    (
                        "unformatted_summary",
                        Map(&[
                            (
                                "#prefix",
                                Str(
                                    "<div id=\"edit-options-summary-options-unformatted_summary-wrapper\">",
                                ),
                            ),
                            ("#suffix", Str("</div>")),
                            (
                                "#id",
                                Str("edit-options-summary-options-unformatted_summary"),
                            ),
                            ("#type", Str("item")),
                            ("#input", Bool(true)),
                            (
                                "#states",
                                Map(&[(
                                    "visible",
                                    Map(&[
                                        (
                                            ":input[name=\"options[default_action]\"]",
                                            Map(&[("value", Str("summary"))]),
                                        ),
                                        (
                                            ":input[name=\"options[summary][format]\"]",
                                            Map(&[("value", Str("unformatted_summary"))]),
                                        ),
                                    ]),
                                )]),
                            ),
                            ("#default_value", List(&[])),
                            (
                                "base_path",
                                Map(&[
                                    ("#type", Str("textfield")),
                                    ("#title", Map(&[("$t", Str("Base path"))])),
                                    ("#default_value", Str("")),
                                    (
                                        "#description",
                                        Map(&[(
                                            "$t",
                                            Str(
                                                "Define the base path for links in this summary\n        view, i.e. http://example.com/<strong>your_view_path/archive</strong>.\n        Do not include beginning and ending forward slash. If this value\n        is empty, views will use the first path found as the base path,\n        in page displays, or / if no path could be found.",
                                            ),
                                        )]),
                                    ),
                                ]),
                            ),
                            (
                                "count",
                                Map(&[
                                    ("#type", Str("checkbox")),
                                    ("#default_value", Bool(true)),
                                    (
                                        "#title",
                                        Map(&[("$t", Str("Display record count with link"))]),
                                    ),
                                ]),
                            ),
                            (
                                "override",
                                Map(&[
                                    ("#type", Str("checkbox")),
                                    ("#default_value", Bool(false)),
                                    (
                                        "#title",
                                        Map(&[("$t", Str("Override number of items to display"))]),
                                    ),
                                ]),
                            ),
                            (
                                "items_per_page",
                                Map(&[
                                    ("#type", Str("textfield")),
                                    ("#title", Map(&[("$t", Str("Items to display"))])),
                                    ("#default_value", Int(25)),
                                    (
                                        "#states",
                                        Map(&[(
                                            "visible",
                                            Map(&[(
                                                ":input[name=\"options[summary][options][unformatted_summary][override]\"]",
                                                Map(&[("checked", Bool(true))]),
                                            )]),
                                        )]),
                                    ),
                                ]),
                            ),
                            (
                                "inline",
                                Map(&[
                                    ("#type", Str("checkbox")),
                                    ("#default_value", Bool(false)),
                                    ("#title", Map(&[("$t", Str("Display items inline"))])),
                                ]),
                            ),
                            (
                                "separator",
                                Map(&[
                                    ("#type", Str("textfield")),
                                    ("#title", Map(&[("$t", Str("Separator"))])),
                                    ("#default_value", Str("")),
                                ]),
                            ),
                        ]),
                    ),
                    (
                        "default_summary",
                        Map(&[
                            (
                                "#prefix",
                                Str(
                                    "<div id=\"edit-options-summary-options-default_summary-wrapper\">",
                                ),
                            ),
                            ("#suffix", Str("</div>")),
                            ("#id", Str("edit-options-summary-options-default_summary")),
                            ("#type", Str("item")),
                            ("#input", Bool(true)),
                            (
                                "#states",
                                Map(&[(
                                    "visible",
                                    Map(&[
                                        (
                                            ":input[name=\"options[default_action]\"]",
                                            Map(&[("value", Str("summary"))]),
                                        ),
                                        (
                                            ":input[name=\"options[summary][format]\"]",
                                            Map(&[("value", Str("default_summary"))]),
                                        ),
                                    ]),
                                )]),
                            ),
                            ("#default_value", List(&[])),
                            (
                                "base_path",
                                Map(&[
                                    ("#type", Str("textfield")),
                                    ("#title", Map(&[("$t", Str("Base path"))])),
                                    ("#default_value", Str("")),
                                    (
                                        "#description",
                                        Map(&[(
                                            "$t",
                                            Str(
                                                "Define the base path for links in this summary\n        view, i.e. http://example.com/<strong>your_view_path/archive</strong>.\n        Do not include beginning and ending forward slash. If this value\n        is empty, views will use the first path found as the base path,\n        in page displays, or / if no path could be found.",
                                            ),
                                        )]),
                                    ),
                                ]),
                            ),
                            (
                                "count",
                                Map(&[
                                    ("#type", Str("checkbox")),
                                    ("#default_value", Bool(true)),
                                    (
                                        "#title",
                                        Map(&[("$t", Str("Display record count with link"))]),
                                    ),
                                ]),
                            ),
                            (
                                "override",
                                Map(&[
                                    ("#type", Str("checkbox")),
                                    ("#default_value", Bool(false)),
                                    (
                                        "#title",
                                        Map(&[("$t", Str("Override number of items to display"))]),
                                    ),
                                ]),
                            ),
                            (
                                "items_per_page",
                                Map(&[
                                    ("#type", Str("textfield")),
                                    ("#title", Map(&[("$t", Str("Items to display"))])),
                                    ("#default_value", Int(25)),
                                    (
                                        "#states",
                                        Map(&[(
                                            "visible",
                                            Map(&[(
                                                ":input[name=\"options[summary][options][default_summary][override]\"]",
                                                Map(&[("checked", Bool(true))]),
                                            )]),
                                        )]),
                                    ),
                                ]),
                            ),
                        ]),
                    ),
                ]),
            ),
        ]),
    ),
    (
        "argument_present",
        Map(&[
            ("#type", Str("details")),
            (
                "#title",
                Map(&[(
                    "$t",
                    Str("When the filter value <em>IS</em> in the URL or a default is provided"),
                )]),
            ),
            ("#open", Bool(true)),
        ]),
    ),
    (
        "title_enable",
        Map(&[
            ("#type", Str("checkbox")),
            ("#title", Map(&[("$t", Str("Override title"))])),
            ("#default_value", Map(&[("$v", Str("opt.title_enable"))])),
            ("#fieldset", Str("argument_present")),
        ]),
    ),
    (
        "title",
        Map(&[
            ("#type", Str("textfield")),
            ("#title", Map(&[("$t", Str("Provide title"))])),
            ("#title_display", Str("invisible")),
            ("#default_value", Map(&[("$v", Str("opt.title"))])),
            (
                "#description",
                Map(&[(
                    "$t",
                    Str(
                        "Override the view and other argument titles. You may use Twig syntax in this field.",
                    ),
                )]),
            ),
            (
                "#states",
                Map(&[(
                    "visible",
                    Map(&[(
                        ":input[name=\"options[title_enable]\"]",
                        Map(&[("checked", Bool(true))]),
                    )]),
                )]),
            ),
            ("#fieldset", Str("argument_present")),
        ]),
    ),
    (
        "token_help",
        Map(&[
            ("#type", Str("details")),
            ("#title", Map(&[("$t", Str("Replacement patterns"))])),
            ("#value", List(&[])),
            (
                "#states",
                Map(&[(
                    "visible",
                    List(&[
                        Map(&[(
                            ":input[name=\"options[title_enable]\"]",
                            Map(&[("checked", Bool(true))]),
                        )]),
                        Map(&[(
                            ":input[name=\"options[exception][title_enable]\"]",
                            Map(&[("checked", Bool(true))]),
                        )]),
                    ]),
                )]),
            ),
        ]),
    ),
    (
        "specify_validation",
        Map(&[
            ("#type", Str("checkbox")),
            ("#title", Map(&[("$t", Str("Specify validation criteria"))])),
            (
                "#default_value",
                Map(&[("$v", Str("opt.specify_validation"))]),
            ),
            ("#fieldset", Str("argument_present")),
        ]),
    ),
    (
        "validate",
        Map(&[
            ("#type", Str("container")),
            ("#fieldset", Str("argument_present")),
            (
                "type",
                Map(&[
                    ("#type", Str("select")),
                    ("#title", Map(&[("$t", Str("Validator"))])),
                    ("#default_value", Map(&[("$v", Str("opt.validate.type"))])),
                    (
                        "#states",
                        Map(&[(
                            "visible",
                            Map(&[(
                                ":input[name=\"options[specify_validation]\"]",
                                Map(&[("checked", Bool(true))]),
                            )]),
                        )]),
                    ),
                    (
                        "#options",
                        Map(&[
                            ("none", Map(&[("$t", Str("- Basic validation -"))])),
                            ("entity---action", Map(&[("$t", Str("Action"))])),
                            (
                                "entity---base_field_override",
                                Map(&[("$t", Str("Base field override"))]),
                            ),
                            ("entity---block", Map(&[("$t", Str("Block"))])),
                            (
                                "entity---block_content_type",
                                Map(&[("$t", Str("Block type"))]),
                            ),
                            ("entity---node", Map(&[("$t", Str("Content"))])),
                            (
                                "entity---block_content",
                                Map(&[("$t", Str("Content block"))]),
                            ),
                            ("entity---node_type", Map(&[("$t", Str("Content type"))])),
                            (
                                "entity---menu_link_content",
                                Map(&[("$t", Str("Custom menu link"))]),
                            ),
                            ("entity---date_format", Map(&[("$t", Str("Date format"))])),
                            ("entity---design_token", Map(&[("$t", Str("Design token"))])),
                            (
                                "entity---entity_form_display",
                                Map(&[("$t", Str("Entity form display"))]),
                            ),
                            (
                                "entity---entity_view_display",
                                Map(&[("$t", Str("Entity view display"))]),
                            ),
                            ("entity---field_config", Map(&[("$t", Str("Field"))])),
                            (
                                "entity---field_storage_config",
                                Map(&[("$t", Str("Field storage"))]),
                            ),
                            ("entity---file", Map(&[("$t", Str("File"))])),
                            (
                                "entity---entity_form_mode",
                                Map(&[("$t", Str("Form mode"))]),
                            ),
                            ("entity---image_style", Map(&[("$t", Str("Image style"))])),
                            ("entity---menu", Map(&[("$t", Str("Menu"))])),
                            ("numeric", Map(&[("$t", Str("Numeric"))])),
                            ("entity---user_role", Map(&[("$t", Str("Role"))])),
                            (
                                "entity---taxonomy_term",
                                Map(&[("$t", Str("Taxonomy term"))]),
                            ),
                            (
                                "taxonomy_term_name",
                                Map(&[("$t", Str("Taxonomy term name"))]),
                            ),
                            (
                                "entity---taxonomy_vocabulary",
                                Map(&[("$t", Str("Taxonomy vocabulary"))]),
                            ),
                            ("entity---editor", Map(&[("$t", Str("Text editor"))])),
                            ("entity---filter_format", Map(&[("$t", Str("Text format"))])),
                            ("entity---path_alias", Map(&[("$t", Str("URL alias"))])),
                            ("entity---user", Map(&[("$t", Str("User ID"))])),
                            ("user_name", Map(&[("$t", Str("User name"))])),
                            ("entity---view", Map(&[("$t", Str("View"))])),
                            (
                                "entity---entity_view_mode",
                                Map(&[("$t", Str("View mode"))]),
                            ),
                        ]),
                    ),
                ]),
            ),
            (
                "options",
                Map(&[
                    (
                        "taxonomy_term_name",
                        Map(&[
                            (
                                "#prefix",
                                Str(
                                    "<div id=\"edit-options-validate-options-taxonomy_term_name-wrapper\">",
                                ),
                            ),
                            ("#suffix", Str("</div>")),
                            ("#type", Str("item")),
                            ("#input", Bool(true)),
                            (
                                "#states",
                                Map(&[(
                                    "visible",
                                    Map(&[
                                        (
                                            ":input[name=\"options[specify_validation]\"]",
                                            Map(&[("checked", Bool(true))]),
                                        ),
                                        (
                                            ":input[name=\"options[validate][type]\"]",
                                            Map(&[("value", Str("taxonomy_term_name"))]),
                                        ),
                                    ]),
                                )]),
                            ),
                            (
                                "#id",
                                Str("edit-options-validate-options-taxonomy_term_name"),
                            ),
                            ("#default_value", List(&[])),
                            (
                                "bundles",
                                Map(&[
                                    ("#title", Str("Vocabulary")),
                                    ("#default_value", List(&[])),
                                    ("#type", Str("checkboxes")),
                                    ("#options", List(&[])),
                                    (
                                        "#description",
                                        Map(&[(
                                            "$t",
                                            Str("If none are selected, all are allowed."),
                                        )]),
                                    ),
                                ]),
                            ),
                            (
                                "access",
                                Map(&[
                                    ("#type", Str("checkbox")),
                                    (
                                        "#title",
                                        Map(&[
                                            ("$t", Str("Validate user has access to the %name")),
                                            (
                                                "$args",
                                                Map(&[(
                                                    "%name",
                                                    Map(&[("$t", Str("Taxonomy term"))]),
                                                )]),
                                            ),
                                        ]),
                                    ),
                                    ("#default_value", Bool(false)),
                                ]),
                            ),
                            (
                                "operation",
                                Map(&[
                                    ("#type", Str("radios")),
                                    ("#title", Map(&[("$t", Str("Access operation to check"))])),
                                    (
                                        "#options",
                                        Map(&[
                                            ("view", Map(&[("$t", Str("View"))])),
                                            ("update", Map(&[("$t", Str("Edit"))])),
                                            ("delete", Map(&[("$t", Str("Delete"))])),
                                        ]),
                                    ),
                                    ("#default_value", Str("view")),
                                    (
                                        "#states",
                                        Map(&[(
                                            "visible",
                                            Map(&[(
                                                ":input[name=\"options[validate][options][taxonomy_term_name][access]\"]",
                                                Map(&[("checked", Bool(true))]),
                                            )]),
                                        )]),
                                    ),
                                ]),
                            ),
                            (
                                "transform",
                                Map(&[
                                    ("#type", Str("checkbox")),
                                    (
                                        "#title",
                                        Map(&[(
                                            "$t",
                                            Str(
                                                "Transform dashes in URL to spaces in term name filter values",
                                            ),
                                        )]),
                                    ),
                                    ("#default_value", Bool(false)),
                                ]),
                            ),
                        ]),
                    ),
                    (
                        "user_name",
                        Map(&[
                            (
                                "#prefix",
                                Str("<div id=\"edit-options-validate-options-user_name-wrapper\">"),
                            ),
                            ("#suffix", Str("</div>")),
                            ("#type", Str("item")),
                            ("#input", Bool(true)),
                            (
                                "#states",
                                Map(&[(
                                    "visible",
                                    Map(&[
                                        (
                                            ":input[name=\"options[specify_validation]\"]",
                                            Map(&[("checked", Bool(true))]),
                                        ),
                                        (
                                            ":input[name=\"options[validate][type]\"]",
                                            Map(&[("value", Str("user_name"))]),
                                        ),
                                    ]),
                                )]),
                            ),
                            ("#id", Str("edit-options-validate-options-user_name")),
                            ("#default_value", List(&[])),
                            (
                                "access",
                                Map(&[
                                    ("#type", Str("checkbox")),
                                    (
                                        "#title",
                                        Map(&[
                                            ("$t", Str("Validate user has access to the %name")),
                                            (
                                                "$args",
                                                Map(&[("%name", Map(&[("$t", Str("User"))]))]),
                                            ),
                                        ]),
                                    ),
                                    ("#default_value", Bool(false)),
                                ]),
                            ),
                            (
                                "operation",
                                Map(&[
                                    ("#type", Str("radios")),
                                    ("#title", Map(&[("$t", Str("Access operation to check"))])),
                                    (
                                        "#options",
                                        Map(&[
                                            ("view", Map(&[("$t", Str("View"))])),
                                            ("update", Map(&[("$t", Str("Edit"))])),
                                            ("delete", Map(&[("$t", Str("Delete"))])),
                                        ]),
                                    ),
                                    ("#default_value", Str("view")),
                                    (
                                        "#states",
                                        Map(&[(
                                            "visible",
                                            Map(&[(
                                                ":input[name=\"options[validate][options][user_name][access]\"]",
                                                Map(&[("checked", Bool(true))]),
                                            )]),
                                        )]),
                                    ),
                                ]),
                            ),
                            (
                                "multiple",
                                Map(&[
                                    ("#type", Str("radios")),
                                    ("#title", Map(&[("$t", Str("Multiple arguments"))])),
                                    (
                                        "#options",
                                        List(&[
                                            Map(&[
                                                ("$t", Str("Single name")),
                                                (
                                                    "$args",
                                                    Map(&[("%type", Map(&[("$t", Str("User"))]))]),
                                                ),
                                            ]),
                                            Map(&[
                                                (
                                                    "$t",
                                                    Str("One or more names separated by , or +"),
                                                ),
                                                (
                                                    "$args",
                                                    Map(&[("%type", Map(&[("$t", Str("User"))]))]),
                                                ),
                                            ]),
                                        ]),
                                    ),
                                    ("#default_value", Str("")),
                                ]),
                            ),
                            (
                                "restrict_roles",
                                Map(&[
                                    ("#type", Str("checkbox")),
                                    ("#title", Map(&[("$t", Str("Restrict user based on role"))])),
                                    ("#default_value", Bool(false)),
                                ]),
                            ),
                            (
                                "roles",
                                Map(&[
                                    ("#type", Str("checkboxes")),
                                    (
                                        "#title",
                                        Map(&[("$t", Str("Restrict to the selected roles"))]),
                                    ),
                                    (
                                        "#options",
                                        Map(&[
                                            ("authenticated", Str("Authenticated user")),
                                            ("content_editor", Str("Content editor")),
                                            ("administrator", Str("Administrator")),
                                        ]),
                                    ),
                                    ("#default_value", List(&[])),
                                    (
                                        "#description",
                                        Map(&[(
                                            "$t",
                                            Str(
                                                "If no roles are selected, users from any role will be allowed.",
                                            ),
                                        )]),
                                    ),
                                    (
                                        "#states",
                                        Map(&[(
                                            "visible",
                                            Map(&[(
                                                ":input[name=\"options[validate][options][user_name][restrict_roles]\"]",
                                                Map(&[("checked", Bool(true))]),
                                            )]),
                                        )]),
                                    ),
                                ]),
                            ),
                        ]),
                    ),
                    (
                        "entity---block",
                        Map(&[
                            (
                                "#prefix",
                                Str(
                                    "<div id=\"edit-options-validate-options-entity---block-wrapper\">",
                                ),
                            ),
                            ("#suffix", Str("</div>")),
                            ("#type", Str("item")),
                            ("#input", Bool(true)),
                            (
                                "#states",
                                Map(&[(
                                    "visible",
                                    Map(&[
                                        (
                                            ":input[name=\"options[specify_validation]\"]",
                                            Map(&[("checked", Bool(true))]),
                                        ),
                                        (
                                            ":input[name=\"options[validate][type]\"]",
                                            Map(&[("value", Str("entity---block"))]),
                                        ),
                                    ]),
                                )]),
                            ),
                            ("#id", Str("edit-options-validate-options-entity---block")),
                            ("#default_value", List(&[])),
                            (
                                "access",
                                Map(&[
                                    ("#type", Str("checkbox")),
                                    (
                                        "#title",
                                        Map(&[
                                            ("$t", Str("Validate user has access to the %name")),
                                            (
                                                "$args",
                                                Map(&[("%name", Map(&[("$t", Str("Block"))]))]),
                                            ),
                                        ]),
                                    ),
                                    ("#default_value", Bool(false)),
                                ]),
                            ),
                            (
                                "operation",
                                Map(&[
                                    ("#type", Str("radios")),
                                    ("#title", Map(&[("$t", Str("Access operation to check"))])),
                                    (
                                        "#options",
                                        Map(&[
                                            ("view", Map(&[("$t", Str("View"))])),
                                            ("update", Map(&[("$t", Str("Edit"))])),
                                            ("delete", Map(&[("$t", Str("Delete"))])),
                                        ]),
                                    ),
                                    ("#default_value", Str("view")),
                                    (
                                        "#states",
                                        Map(&[(
                                            "visible",
                                            Map(&[(
                                                ":input[name=\"options[validate][options][entity---block][access]\"]",
                                                Map(&[("checked", Bool(true))]),
                                            )]),
                                        )]),
                                    ),
                                ]),
                            ),
                            (
                                "multiple",
                                Map(&[
                                    ("#type", Str("radios")),
                                    ("#title", Map(&[("$t", Str("Multiple arguments"))])),
                                    (
                                        "#options",
                                        List(&[
                                            Map(&[
                                                ("$t", Str("Single ID")),
                                                (
                                                    "$args",
                                                    Map(&[("%type", Map(&[("$t", Str("Block"))]))]),
                                                ),
                                            ]),
                                            Map(&[
                                                ("$t", Str("One or more IDs separated by , or +")),
                                                (
                                                    "$args",
                                                    Map(&[("%type", Map(&[("$t", Str("Block"))]))]),
                                                ),
                                            ]),
                                        ]),
                                    ),
                                    ("#default_value", Str("")),
                                ]),
                            ),
                        ]),
                    ),
                    (
                        "entity---block_content",
                        Map(&[
                            (
                                "#prefix",
                                Str(
                                    "<div id=\"edit-options-validate-options-entity---block_content-wrapper\">",
                                ),
                            ),
                            ("#suffix", Str("</div>")),
                            ("#type", Str("item")),
                            ("#input", Bool(true)),
                            (
                                "#states",
                                Map(&[(
                                    "visible",
                                    Map(&[
                                        (
                                            ":input[name=\"options[specify_validation]\"]",
                                            Map(&[("checked", Bool(true))]),
                                        ),
                                        (
                                            ":input[name=\"options[validate][type]\"]",
                                            Map(&[("value", Str("entity---block_content"))]),
                                        ),
                                    ]),
                                )]),
                            ),
                            (
                                "#id",
                                Str("edit-options-validate-options-entity---block_content"),
                            ),
                            ("#default_value", List(&[])),
                            (
                                "bundles",
                                Map(&[
                                    ("#title", Str("Block type")),
                                    ("#default_value", List(&[])),
                                    ("#type", Str("checkboxes")),
                                    ("#options", Map(&[("basic", Str("Basic block"))])),
                                    (
                                        "#description",
                                        Map(&[(
                                            "$t",
                                            Str("If none are selected, all are allowed."),
                                        )]),
                                    ),
                                ]),
                            ),
                            (
                                "access",
                                Map(&[
                                    ("#type", Str("checkbox")),
                                    (
                                        "#title",
                                        Map(&[
                                            ("$t", Str("Validate user has access to the %name")),
                                            (
                                                "$args",
                                                Map(&[(
                                                    "%name",
                                                    Map(&[("$t", Str("Content block"))]),
                                                )]),
                                            ),
                                        ]),
                                    ),
                                    ("#default_value", Bool(false)),
                                ]),
                            ),
                            (
                                "operation",
                                Map(&[
                                    ("#type", Str("radios")),
                                    ("#title", Map(&[("$t", Str("Access operation to check"))])),
                                    (
                                        "#options",
                                        Map(&[
                                            ("view", Map(&[("$t", Str("View"))])),
                                            ("update", Map(&[("$t", Str("Edit"))])),
                                            ("delete", Map(&[("$t", Str("Delete"))])),
                                        ]),
                                    ),
                                    ("#default_value", Str("view")),
                                    (
                                        "#states",
                                        Map(&[(
                                            "visible",
                                            Map(&[(
                                                ":input[name=\"options[validate][options][entity---block_content][access]\"]",
                                                Map(&[("checked", Bool(true))]),
                                            )]),
                                        )]),
                                    ),
                                ]),
                            ),
                            (
                                "multiple",
                                Map(&[
                                    ("#type", Str("radios")),
                                    ("#title", Map(&[("$t", Str("Multiple arguments"))])),
                                    (
                                        "#options",
                                        List(&[
                                            Map(&[
                                                ("$t", Str("Single ID")),
                                                (
                                                    "$args",
                                                    Map(&[(
                                                        "%type",
                                                        Map(&[("$t", Str("Content block"))]),
                                                    )]),
                                                ),
                                            ]),
                                            Map(&[
                                                ("$t", Str("One or more IDs separated by , or +")),
                                                (
                                                    "$args",
                                                    Map(&[(
                                                        "%type",
                                                        Map(&[("$t", Str("Content block"))]),
                                                    )]),
                                                ),
                                            ]),
                                        ]),
                                    ),
                                    ("#default_value", Str("")),
                                ]),
                            ),
                        ]),
                    ),
                    (
                        "entity---block_content_type",
                        Map(&[
                            (
                                "#prefix",
                                Str(
                                    "<div id=\"edit-options-validate-options-entity---block_content_type-wrapper\">",
                                ),
                            ),
                            ("#suffix", Str("</div>")),
                            ("#type", Str("item")),
                            ("#input", Bool(true)),
                            (
                                "#states",
                                Map(&[(
                                    "visible",
                                    Map(&[
                                        (
                                            ":input[name=\"options[specify_validation]\"]",
                                            Map(&[("checked", Bool(true))]),
                                        ),
                                        (
                                            ":input[name=\"options[validate][type]\"]",
                                            Map(&[("value", Str("entity---block_content_type"))]),
                                        ),
                                    ]),
                                )]),
                            ),
                            (
                                "#id",
                                Str("edit-options-validate-options-entity---block_content_type"),
                            ),
                            ("#default_value", List(&[])),
                            (
                                "access",
                                Map(&[
                                    ("#type", Str("checkbox")),
                                    (
                                        "#title",
                                        Map(&[
                                            ("$t", Str("Validate user has access to the %name")),
                                            (
                                                "$args",
                                                Map(&[(
                                                    "%name",
                                                    Map(&[("$t", Str("Block type"))]),
                                                )]),
                                            ),
                                        ]),
                                    ),
                                    ("#default_value", Bool(false)),
                                ]),
                            ),
                            (
                                "operation",
                                Map(&[
                                    ("#type", Str("radios")),
                                    ("#title", Map(&[("$t", Str("Access operation to check"))])),
                                    (
                                        "#options",
                                        Map(&[
                                            ("view", Map(&[("$t", Str("View"))])),
                                            ("update", Map(&[("$t", Str("Edit"))])),
                                            ("delete", Map(&[("$t", Str("Delete"))])),
                                        ]),
                                    ),
                                    ("#default_value", Str("view")),
                                    (
                                        "#states",
                                        Map(&[(
                                            "visible",
                                            Map(&[(
                                                ":input[name=\"options[validate][options][entity---block_content_type][access]\"]",
                                                Map(&[("checked", Bool(true))]),
                                            )]),
                                        )]),
                                    ),
                                ]),
                            ),
                            (
                                "multiple",
                                Map(&[
                                    ("#type", Str("radios")),
                                    ("#title", Map(&[("$t", Str("Multiple arguments"))])),
                                    (
                                        "#options",
                                        List(&[
                                            Map(&[
                                                ("$t", Str("Single ID")),
                                                (
                                                    "$args",
                                                    Map(&[(
                                                        "%type",
                                                        Map(&[("$t", Str("Block type"))]),
                                                    )]),
                                                ),
                                            ]),
                                            Map(&[
                                                ("$t", Str("One or more IDs separated by , or +")),
                                                (
                                                    "$args",
                                                    Map(&[(
                                                        "%type",
                                                        Map(&[("$t", Str("Block type"))]),
                                                    )]),
                                                ),
                                            ]),
                                        ]),
                                    ),
                                    ("#default_value", Str("")),
                                ]),
                            ),
                        ]),
                    ),
                    (
                        "entity---editor",
                        Map(&[
                            (
                                "#prefix",
                                Str(
                                    "<div id=\"edit-options-validate-options-entity---editor-wrapper\">",
                                ),
                            ),
                            ("#suffix", Str("</div>")),
                            ("#type", Str("item")),
                            ("#input", Bool(true)),
                            (
                                "#states",
                                Map(&[(
                                    "visible",
                                    Map(&[
                                        (
                                            ":input[name=\"options[specify_validation]\"]",
                                            Map(&[("checked", Bool(true))]),
                                        ),
                                        (
                                            ":input[name=\"options[validate][type]\"]",
                                            Map(&[("value", Str("entity---editor"))]),
                                        ),
                                    ]),
                                )]),
                            ),
                            ("#id", Str("edit-options-validate-options-entity---editor")),
                            ("#default_value", List(&[])),
                            (
                                "access",
                                Map(&[
                                    ("#type", Str("checkbox")),
                                    (
                                        "#title",
                                        Map(&[
                                            ("$t", Str("Validate user has access to the %name")),
                                            (
                                                "$args",
                                                Map(&[(
                                                    "%name",
                                                    Map(&[("$t", Str("Text editor"))]),
                                                )]),
                                            ),
                                        ]),
                                    ),
                                    ("#default_value", Bool(false)),
                                ]),
                            ),
                            (
                                "operation",
                                Map(&[
                                    ("#type", Str("radios")),
                                    ("#title", Map(&[("$t", Str("Access operation to check"))])),
                                    (
                                        "#options",
                                        Map(&[
                                            ("view", Map(&[("$t", Str("View"))])),
                                            ("update", Map(&[("$t", Str("Edit"))])),
                                            ("delete", Map(&[("$t", Str("Delete"))])),
                                        ]),
                                    ),
                                    ("#default_value", Str("view")),
                                    (
                                        "#states",
                                        Map(&[(
                                            "visible",
                                            Map(&[(
                                                ":input[name=\"options[validate][options][entity---editor][access]\"]",
                                                Map(&[("checked", Bool(true))]),
                                            )]),
                                        )]),
                                    ),
                                ]),
                            ),
                            (
                                "multiple",
                                Map(&[
                                    ("#type", Str("radios")),
                                    ("#title", Map(&[("$t", Str("Multiple arguments"))])),
                                    (
                                        "#options",
                                        List(&[
                                            Map(&[
                                                ("$t", Str("Single ID")),
                                                (
                                                    "$args",
                                                    Map(&[(
                                                        "%type",
                                                        Map(&[("$t", Str("Text editor"))]),
                                                    )]),
                                                ),
                                            ]),
                                            Map(&[
                                                ("$t", Str("One or more IDs separated by , or +")),
                                                (
                                                    "$args",
                                                    Map(&[(
                                                        "%type",
                                                        Map(&[("$t", Str("Text editor"))]),
                                                    )]),
                                                ),
                                            ]),
                                        ]),
                                    ),
                                    ("#default_value", Str("")),
                                ]),
                            ),
                        ]),
                    ),
                    (
                        "entity---field_storage_config",
                        Map(&[
                            (
                                "#prefix",
                                Str(
                                    "<div id=\"edit-options-validate-options-entity---field_storage_config-wrapper\">",
                                ),
                            ),
                            ("#suffix", Str("</div>")),
                            ("#type", Str("item")),
                            ("#input", Bool(true)),
                            (
                                "#states",
                                Map(&[(
                                    "visible",
                                    Map(&[
                                        (
                                            ":input[name=\"options[specify_validation]\"]",
                                            Map(&[("checked", Bool(true))]),
                                        ),
                                        (
                                            ":input[name=\"options[validate][type]\"]",
                                            Map(&[("value", Str("entity---field_storage_config"))]),
                                        ),
                                    ]),
                                )]),
                            ),
                            (
                                "#id",
                                Str("edit-options-validate-options-entity---field_storage_config"),
                            ),
                            ("#default_value", List(&[])),
                            (
                                "access",
                                Map(&[
                                    ("#type", Str("checkbox")),
                                    (
                                        "#title",
                                        Map(&[
                                            ("$t", Str("Validate user has access to the %name")),
                                            (
                                                "$args",
                                                Map(&[(
                                                    "%name",
                                                    Map(&[("$t", Str("Field storage"))]),
                                                )]),
                                            ),
                                        ]),
                                    ),
                                    ("#default_value", Bool(false)),
                                ]),
                            ),
                            (
                                "operation",
                                Map(&[
                                    ("#type", Str("radios")),
                                    ("#title", Map(&[("$t", Str("Access operation to check"))])),
                                    (
                                        "#options",
                                        Map(&[
                                            ("view", Map(&[("$t", Str("View"))])),
                                            ("update", Map(&[("$t", Str("Edit"))])),
                                            ("delete", Map(&[("$t", Str("Delete"))])),
                                        ]),
                                    ),
                                    ("#default_value", Str("view")),
                                    (
                                        "#states",
                                        Map(&[(
                                            "visible",
                                            Map(&[(
                                                ":input[name=\"options[validate][options][entity---field_storage_config][access]\"]",
                                                Map(&[("checked", Bool(true))]),
                                            )]),
                                        )]),
                                    ),
                                ]),
                            ),
                            (
                                "multiple",
                                Map(&[
                                    ("#type", Str("radios")),
                                    ("#title", Map(&[("$t", Str("Multiple arguments"))])),
                                    (
                                        "#options",
                                        List(&[
                                            Map(&[
                                                ("$t", Str("Single ID")),
                                                (
                                                    "$args",
                                                    Map(&[(
                                                        "%type",
                                                        Map(&[("$t", Str("Field storage"))]),
                                                    )]),
                                                ),
                                            ]),
                                            Map(&[
                                                ("$t", Str("One or more IDs separated by , or +")),
                                                (
                                                    "$args",
                                                    Map(&[(
                                                        "%type",
                                                        Map(&[("$t", Str("Field storage"))]),
                                                    )]),
                                                ),
                                            ]),
                                        ]),
                                    ),
                                    ("#default_value", Str("")),
                                ]),
                            ),
                        ]),
                    ),
                    (
                        "entity---field_config",
                        Map(&[
                            (
                                "#prefix",
                                Str(
                                    "<div id=\"edit-options-validate-options-entity---field_config-wrapper\">",
                                ),
                            ),
                            ("#suffix", Str("</div>")),
                            ("#type", Str("item")),
                            ("#input", Bool(true)),
                            (
                                "#states",
                                Map(&[(
                                    "visible",
                                    Map(&[
                                        (
                                            ":input[name=\"options[specify_validation]\"]",
                                            Map(&[("checked", Bool(true))]),
                                        ),
                                        (
                                            ":input[name=\"options[validate][type]\"]",
                                            Map(&[("value", Str("entity---field_config"))]),
                                        ),
                                    ]),
                                )]),
                            ),
                            (
                                "#id",
                                Str("edit-options-validate-options-entity---field_config"),
                            ),
                            ("#default_value", List(&[])),
                            (
                                "access",
                                Map(&[
                                    ("#type", Str("checkbox")),
                                    (
                                        "#title",
                                        Map(&[
                                            ("$t", Str("Validate user has access to the %name")),
                                            (
                                                "$args",
                                                Map(&[("%name", Map(&[("$t", Str("Field"))]))]),
                                            ),
                                        ]),
                                    ),
                                    ("#default_value", Bool(false)),
                                ]),
                            ),
                            (
                                "operation",
                                Map(&[
                                    ("#type", Str("radios")),
                                    ("#title", Map(&[("$t", Str("Access operation to check"))])),
                                    (
                                        "#options",
                                        Map(&[
                                            ("view", Map(&[("$t", Str("View"))])),
                                            ("update", Map(&[("$t", Str("Edit"))])),
                                            ("delete", Map(&[("$t", Str("Delete"))])),
                                        ]),
                                    ),
                                    ("#default_value", Str("view")),
                                    (
                                        "#states",
                                        Map(&[(
                                            "visible",
                                            Map(&[(
                                                ":input[name=\"options[validate][options][entity---field_config][access]\"]",
                                                Map(&[("checked", Bool(true))]),
                                            )]),
                                        )]),
                                    ),
                                ]),
                            ),
                            (
                                "multiple",
                                Map(&[
                                    ("#type", Str("radios")),
                                    ("#title", Map(&[("$t", Str("Multiple arguments"))])),
                                    (
                                        "#options",
                                        List(&[
                                            Map(&[
                                                ("$t", Str("Single ID")),
                                                (
                                                    "$args",
                                                    Map(&[("%type", Map(&[("$t", Str("Field"))]))]),
                                                ),
                                            ]),
                                            Map(&[
                                                ("$t", Str("One or more IDs separated by , or +")),
                                                (
                                                    "$args",
                                                    Map(&[("%type", Map(&[("$t", Str("Field"))]))]),
                                                ),
                                            ]),
                                        ]),
                                    ),
                                    ("#default_value", Str("")),
                                ]),
                            ),
                        ]),
                    ),
                    (
                        "entity---file",
                        Map(&[
                            (
                                "#prefix",
                                Str(
                                    "<div id=\"edit-options-validate-options-entity---file-wrapper\">",
                                ),
                            ),
                            ("#suffix", Str("</div>")),
                            ("#type", Str("item")),
                            ("#input", Bool(true)),
                            (
                                "#states",
                                Map(&[(
                                    "visible",
                                    Map(&[
                                        (
                                            ":input[name=\"options[specify_validation]\"]",
                                            Map(&[("checked", Bool(true))]),
                                        ),
                                        (
                                            ":input[name=\"options[validate][type]\"]",
                                            Map(&[("value", Str("entity---file"))]),
                                        ),
                                    ]),
                                )]),
                            ),
                            ("#id", Str("edit-options-validate-options-entity---file")),
                            ("#default_value", List(&[])),
                            (
                                "access",
                                Map(&[
                                    ("#type", Str("checkbox")),
                                    (
                                        "#title",
                                        Map(&[
                                            ("$t", Str("Validate user has access to the %name")),
                                            (
                                                "$args",
                                                Map(&[("%name", Map(&[("$t", Str("File"))]))]),
                                            ),
                                        ]),
                                    ),
                                    ("#default_value", Bool(false)),
                                ]),
                            ),
                            (
                                "operation",
                                Map(&[
                                    ("#type", Str("radios")),
                                    ("#title", Map(&[("$t", Str("Access operation to check"))])),
                                    (
                                        "#options",
                                        Map(&[
                                            ("view", Map(&[("$t", Str("View"))])),
                                            ("update", Map(&[("$t", Str("Edit"))])),
                                            ("delete", Map(&[("$t", Str("Delete"))])),
                                        ]),
                                    ),
                                    ("#default_value", Str("view")),
                                    (
                                        "#states",
                                        Map(&[(
                                            "visible",
                                            Map(&[(
                                                ":input[name=\"options[validate][options][entity---file][access]\"]",
                                                Map(&[("checked", Bool(true))]),
                                            )]),
                                        )]),
                                    ),
                                ]),
                            ),
                            (
                                "multiple",
                                Map(&[
                                    ("#type", Str("radios")),
                                    ("#title", Map(&[("$t", Str("Multiple arguments"))])),
                                    (
                                        "#options",
                                        List(&[
                                            Map(&[
                                                ("$t", Str("Single ID")),
                                                (
                                                    "$args",
                                                    Map(&[("%type", Map(&[("$t", Str("File"))]))]),
                                                ),
                                            ]),
                                            Map(&[
                                                ("$t", Str("One or more IDs separated by , or +")),
                                                (
                                                    "$args",
                                                    Map(&[("%type", Map(&[("$t", Str("File"))]))]),
                                                ),
                                            ]),
                                        ]),
                                    ),
                                    ("#default_value", Str("")),
                                ]),
                            ),
                        ]),
                    ),
                    (
                        "entity---filter_format",
                        Map(&[
                            (
                                "#prefix",
                                Str(
                                    "<div id=\"edit-options-validate-options-entity---filter_format-wrapper\">",
                                ),
                            ),
                            ("#suffix", Str("</div>")),
                            ("#type", Str("item")),
                            ("#input", Bool(true)),
                            (
                                "#states",
                                Map(&[(
                                    "visible",
                                    Map(&[
                                        (
                                            ":input[name=\"options[specify_validation]\"]",
                                            Map(&[("checked", Bool(true))]),
                                        ),
                                        (
                                            ":input[name=\"options[validate][type]\"]",
                                            Map(&[("value", Str("entity---filter_format"))]),
                                        ),
                                    ]),
                                )]),
                            ),
                            (
                                "#id",
                                Str("edit-options-validate-options-entity---filter_format"),
                            ),
                            ("#default_value", List(&[])),
                            (
                                "access",
                                Map(&[
                                    ("#type", Str("checkbox")),
                                    (
                                        "#title",
                                        Map(&[
                                            ("$t", Str("Validate user has access to the %name")),
                                            (
                                                "$args",
                                                Map(&[(
                                                    "%name",
                                                    Map(&[("$t", Str("Text format"))]),
                                                )]),
                                            ),
                                        ]),
                                    ),
                                    ("#default_value", Bool(false)),
                                ]),
                            ),
                            (
                                "operation",
                                Map(&[
                                    ("#type", Str("radios")),
                                    ("#title", Map(&[("$t", Str("Access operation to check"))])),
                                    (
                                        "#options",
                                        Map(&[
                                            ("view", Map(&[("$t", Str("View"))])),
                                            ("update", Map(&[("$t", Str("Edit"))])),
                                            ("delete", Map(&[("$t", Str("Delete"))])),
                                        ]),
                                    ),
                                    ("#default_value", Str("view")),
                                    (
                                        "#states",
                                        Map(&[(
                                            "visible",
                                            Map(&[(
                                                ":input[name=\"options[validate][options][entity---filter_format][access]\"]",
                                                Map(&[("checked", Bool(true))]),
                                            )]),
                                        )]),
                                    ),
                                ]),
                            ),
                            (
                                "multiple",
                                Map(&[
                                    ("#type", Str("radios")),
                                    ("#title", Map(&[("$t", Str("Multiple arguments"))])),
                                    (
                                        "#options",
                                        List(&[
                                            Map(&[
                                                ("$t", Str("Single ID")),
                                                (
                                                    "$args",
                                                    Map(&[(
                                                        "%type",
                                                        Map(&[("$t", Str("Text format"))]),
                                                    )]),
                                                ),
                                            ]),
                                            Map(&[
                                                ("$t", Str("One or more IDs separated by , or +")),
                                                (
                                                    "$args",
                                                    Map(&[(
                                                        "%type",
                                                        Map(&[("$t", Str("Text format"))]),
                                                    )]),
                                                ),
                                            ]),
                                        ]),
                                    ),
                                    ("#default_value", Str("")),
                                ]),
                            ),
                        ]),
                    ),
                    (
                        "entity---image_style",
                        Map(&[
                            (
                                "#prefix",
                                Str(
                                    "<div id=\"edit-options-validate-options-entity---image_style-wrapper\">",
                                ),
                            ),
                            ("#suffix", Str("</div>")),
                            ("#type", Str("item")),
                            ("#input", Bool(true)),
                            (
                                "#states",
                                Map(&[(
                                    "visible",
                                    Map(&[
                                        (
                                            ":input[name=\"options[specify_validation]\"]",
                                            Map(&[("checked", Bool(true))]),
                                        ),
                                        (
                                            ":input[name=\"options[validate][type]\"]",
                                            Map(&[("value", Str("entity---image_style"))]),
                                        ),
                                    ]),
                                )]),
                            ),
                            (
                                "#id",
                                Str("edit-options-validate-options-entity---image_style"),
                            ),
                            ("#default_value", List(&[])),
                            (
                                "access",
                                Map(&[
                                    ("#type", Str("checkbox")),
                                    (
                                        "#title",
                                        Map(&[
                                            ("$t", Str("Validate user has access to the %name")),
                                            (
                                                "$args",
                                                Map(&[(
                                                    "%name",
                                                    Map(&[("$t", Str("Image style"))]),
                                                )]),
                                            ),
                                        ]),
                                    ),
                                    ("#default_value", Bool(false)),
                                ]),
                            ),
                            (
                                "operation",
                                Map(&[
                                    ("#type", Str("radios")),
                                    ("#title", Map(&[("$t", Str("Access operation to check"))])),
                                    (
                                        "#options",
                                        Map(&[
                                            ("view", Map(&[("$t", Str("View"))])),
                                            ("update", Map(&[("$t", Str("Edit"))])),
                                            ("delete", Map(&[("$t", Str("Delete"))])),
                                        ]),
                                    ),
                                    ("#default_value", Str("view")),
                                    (
                                        "#states",
                                        Map(&[(
                                            "visible",
                                            Map(&[(
                                                ":input[name=\"options[validate][options][entity---image_style][access]\"]",
                                                Map(&[("checked", Bool(true))]),
                                            )]),
                                        )]),
                                    ),
                                ]),
                            ),
                            (
                                "multiple",
                                Map(&[
                                    ("#type", Str("radios")),
                                    ("#title", Map(&[("$t", Str("Multiple arguments"))])),
                                    (
                                        "#options",
                                        List(&[
                                            Map(&[
                                                ("$t", Str("Single ID")),
                                                (
                                                    "$args",
                                                    Map(&[(
                                                        "%type",
                                                        Map(&[("$t", Str("Image style"))]),
                                                    )]),
                                                ),
                                            ]),
                                            Map(&[
                                                ("$t", Str("One or more IDs separated by , or +")),
                                                (
                                                    "$args",
                                                    Map(&[(
                                                        "%type",
                                                        Map(&[("$t", Str("Image style"))]),
                                                    )]),
                                                ),
                                            ]),
                                        ]),
                                    ),
                                    ("#default_value", Str("")),
                                ]),
                            ),
                        ]),
                    ),
                    (
                        "entity---menu_link_content",
                        Map(&[
                            (
                                "#prefix",
                                Str(
                                    "<div id=\"edit-options-validate-options-entity---menu_link_content-wrapper\">",
                                ),
                            ),
                            ("#suffix", Str("</div>")),
                            ("#type", Str("item")),
                            ("#input", Bool(true)),
                            (
                                "#states",
                                Map(&[(
                                    "visible",
                                    Map(&[
                                        (
                                            ":input[name=\"options[specify_validation]\"]",
                                            Map(&[("checked", Bool(true))]),
                                        ),
                                        (
                                            ":input[name=\"options[validate][type]\"]",
                                            Map(&[("value", Str("entity---menu_link_content"))]),
                                        ),
                                    ]),
                                )]),
                            ),
                            (
                                "#id",
                                Str("edit-options-validate-options-entity---menu_link_content"),
                            ),
                            ("#default_value", List(&[])),
                            (
                                "bundles",
                                Map(&[
                                    ("#title", Str("Custom menu link bundle")),
                                    ("#default_value", List(&[])),
                                    ("#type", Str("checkboxes")),
                                    (
                                        "#options",
                                        Map(&[(
                                            "menu_link_content",
                                            Map(&[("$t", Str("Custom menu link"))]),
                                        )]),
                                    ),
                                    (
                                        "#description",
                                        Map(&[(
                                            "$t",
                                            Str("If none are selected, all are allowed."),
                                        )]),
                                    ),
                                ]),
                            ),
                            (
                                "access",
                                Map(&[
                                    ("#type", Str("checkbox")),
                                    (
                                        "#title",
                                        Map(&[
                                            ("$t", Str("Validate user has access to the %name")),
                                            (
                                                "$args",
                                                Map(&[(
                                                    "%name",
                                                    Map(&[("$t", Str("Custom menu link"))]),
                                                )]),
                                            ),
                                        ]),
                                    ),
                                    ("#default_value", Bool(false)),
                                ]),
                            ),
                            (
                                "operation",
                                Map(&[
                                    ("#type", Str("radios")),
                                    ("#title", Map(&[("$t", Str("Access operation to check"))])),
                                    (
                                        "#options",
                                        Map(&[
                                            ("view", Map(&[("$t", Str("View"))])),
                                            ("update", Map(&[("$t", Str("Edit"))])),
                                            ("delete", Map(&[("$t", Str("Delete"))])),
                                        ]),
                                    ),
                                    ("#default_value", Str("view")),
                                    (
                                        "#states",
                                        Map(&[(
                                            "visible",
                                            Map(&[(
                                                ":input[name=\"options[validate][options][entity---menu_link_content][access]\"]",
                                                Map(&[("checked", Bool(true))]),
                                            )]),
                                        )]),
                                    ),
                                ]),
                            ),
                            (
                                "multiple",
                                Map(&[
                                    ("#type", Str("radios")),
                                    ("#title", Map(&[("$t", Str("Multiple arguments"))])),
                                    (
                                        "#options",
                                        List(&[
                                            Map(&[
                                                ("$t", Str("Single ID")),
                                                (
                                                    "$args",
                                                    Map(&[(
                                                        "%type",
                                                        Map(&[("$t", Str("Custom menu link"))]),
                                                    )]),
                                                ),
                                            ]),
                                            Map(&[
                                                ("$t", Str("One or more IDs separated by , or +")),
                                                (
                                                    "$args",
                                                    Map(&[(
                                                        "%type",
                                                        Map(&[("$t", Str("Custom menu link"))]),
                                                    )]),
                                                ),
                                            ]),
                                        ]),
                                    ),
                                    ("#default_value", Str("")),
                                ]),
                            ),
                        ]),
                    ),
                    (
                        "entity---node",
                        Map(&[
                            (
                                "#prefix",
                                Str(
                                    "<div id=\"edit-options-validate-options-entity---node-wrapper\">",
                                ),
                            ),
                            ("#suffix", Str("</div>")),
                            ("#type", Str("item")),
                            ("#input", Bool(true)),
                            (
                                "#states",
                                Map(&[(
                                    "visible",
                                    Map(&[
                                        (
                                            ":input[name=\"options[specify_validation]\"]",
                                            Map(&[("checked", Bool(true))]),
                                        ),
                                        (
                                            ":input[name=\"options[validate][type]\"]",
                                            Map(&[("value", Str("entity---node"))]),
                                        ),
                                    ]),
                                )]),
                            ),
                            ("#id", Str("edit-options-validate-options-entity---node")),
                            ("#default_value", List(&[])),
                            (
                                "bundles",
                                Map(&[
                                    ("#title", Str("Content type")),
                                    ("#default_value", List(&[])),
                                    ("#type", Str("checkboxes")),
                                    ("#options", Map(&[("article", Str("Article"))])),
                                    (
                                        "#description",
                                        Map(&[(
                                            "$t",
                                            Str("If none are selected, all are allowed."),
                                        )]),
                                    ),
                                ]),
                            ),
                            (
                                "access",
                                Map(&[
                                    ("#type", Str("checkbox")),
                                    (
                                        "#title",
                                        Map(&[
                                            ("$t", Str("Validate user has access to the %name")),
                                            (
                                                "$args",
                                                Map(&[("%name", Map(&[("$t", Str("Content"))]))]),
                                            ),
                                        ]),
                                    ),
                                    ("#default_value", Bool(false)),
                                ]),
                            ),
                            (
                                "operation",
                                Map(&[
                                    ("#type", Str("radios")),
                                    ("#title", Map(&[("$t", Str("Access operation to check"))])),
                                    (
                                        "#options",
                                        Map(&[
                                            ("view", Map(&[("$t", Str("View"))])),
                                            ("update", Map(&[("$t", Str("Edit"))])),
                                            ("delete", Map(&[("$t", Str("Delete"))])),
                                        ]),
                                    ),
                                    ("#default_value", Str("view")),
                                    (
                                        "#states",
                                        Map(&[(
                                            "visible",
                                            Map(&[(
                                                ":input[name=\"options[validate][options][entity---node][access]\"]",
                                                Map(&[("checked", Bool(true))]),
                                            )]),
                                        )]),
                                    ),
                                ]),
                            ),
                            (
                                "multiple",
                                Map(&[
                                    ("#type", Str("radios")),
                                    ("#title", Map(&[("$t", Str("Multiple arguments"))])),
                                    (
                                        "#options",
                                        List(&[
                                            Map(&[
                                                ("$t", Str("Single ID")),
                                                (
                                                    "$args",
                                                    Map(&[(
                                                        "%type",
                                                        Map(&[("$t", Str("Content"))]),
                                                    )]),
                                                ),
                                            ]),
                                            Map(&[
                                                ("$t", Str("One or more IDs separated by , or +")),
                                                (
                                                    "$args",
                                                    Map(&[(
                                                        "%type",
                                                        Map(&[("$t", Str("Content"))]),
                                                    )]),
                                                ),
                                            ]),
                                        ]),
                                    ),
                                    ("#default_value", Str("")),
                                ]),
                            ),
                        ]),
                    ),
                    (
                        "entity---node_type",
                        Map(&[
                            (
                                "#prefix",
                                Str(
                                    "<div id=\"edit-options-validate-options-entity---node_type-wrapper\">",
                                ),
                            ),
                            ("#suffix", Str("</div>")),
                            ("#type", Str("item")),
                            ("#input", Bool(true)),
                            (
                                "#states",
                                Map(&[(
                                    "visible",
                                    Map(&[
                                        (
                                            ":input[name=\"options[specify_validation]\"]",
                                            Map(&[("checked", Bool(true))]),
                                        ),
                                        (
                                            ":input[name=\"options[validate][type]\"]",
                                            Map(&[("value", Str("entity---node_type"))]),
                                        ),
                                    ]),
                                )]),
                            ),
                            (
                                "#id",
                                Str("edit-options-validate-options-entity---node_type"),
                            ),
                            ("#default_value", List(&[])),
                            (
                                "access",
                                Map(&[
                                    ("#type", Str("checkbox")),
                                    (
                                        "#title",
                                        Map(&[
                                            ("$t", Str("Validate user has access to the %name")),
                                            (
                                                "$args",
                                                Map(&[(
                                                    "%name",
                                                    Map(&[("$t", Str("Content type"))]),
                                                )]),
                                            ),
                                        ]),
                                    ),
                                    ("#default_value", Bool(false)),
                                ]),
                            ),
                            (
                                "operation",
                                Map(&[
                                    ("#type", Str("radios")),
                                    ("#title", Map(&[("$t", Str("Access operation to check"))])),
                                    (
                                        "#options",
                                        Map(&[
                                            ("view", Map(&[("$t", Str("View"))])),
                                            ("update", Map(&[("$t", Str("Edit"))])),
                                            ("delete", Map(&[("$t", Str("Delete"))])),
                                        ]),
                                    ),
                                    ("#default_value", Str("view")),
                                    (
                                        "#states",
                                        Map(&[(
                                            "visible",
                                            Map(&[(
                                                ":input[name=\"options[validate][options][entity---node_type][access]\"]",
                                                Map(&[("checked", Bool(true))]),
                                            )]),
                                        )]),
                                    ),
                                ]),
                            ),
                            (
                                "multiple",
                                Map(&[
                                    ("#type", Str("radios")),
                                    ("#title", Map(&[("$t", Str("Multiple arguments"))])),
                                    (
                                        "#options",
                                        List(&[
                                            Map(&[
                                                ("$t", Str("Single ID")),
                                                (
                                                    "$args",
                                                    Map(&[(
                                                        "%type",
                                                        Map(&[("$t", Str("Content type"))]),
                                                    )]),
                                                ),
                                            ]),
                                            Map(&[
                                                ("$t", Str("One or more IDs separated by , or +")),
                                                (
                                                    "$args",
                                                    Map(&[(
                                                        "%type",
                                                        Map(&[("$t", Str("Content type"))]),
                                                    )]),
                                                ),
                                            ]),
                                        ]),
                                    ),
                                    ("#default_value", Str("")),
                                ]),
                            ),
                        ]),
                    ),
                    (
                        "entity---path_alias",
                        Map(&[
                            (
                                "#prefix",
                                Str(
                                    "<div id=\"edit-options-validate-options-entity---path_alias-wrapper\">",
                                ),
                            ),
                            ("#suffix", Str("</div>")),
                            ("#type", Str("item")),
                            ("#input", Bool(true)),
                            (
                                "#states",
                                Map(&[(
                                    "visible",
                                    Map(&[
                                        (
                                            ":input[name=\"options[specify_validation]\"]",
                                            Map(&[("checked", Bool(true))]),
                                        ),
                                        (
                                            ":input[name=\"options[validate][type]\"]",
                                            Map(&[("value", Str("entity---path_alias"))]),
                                        ),
                                    ]),
                                )]),
                            ),
                            (
                                "#id",
                                Str("edit-options-validate-options-entity---path_alias"),
                            ),
                            ("#default_value", List(&[])),
                            (
                                "access",
                                Map(&[
                                    ("#type", Str("checkbox")),
                                    (
                                        "#title",
                                        Map(&[
                                            ("$t", Str("Validate user has access to the %name")),
                                            (
                                                "$args",
                                                Map(&[("%name", Map(&[("$t", Str("URL alias"))]))]),
                                            ),
                                        ]),
                                    ),
                                    ("#default_value", Bool(false)),
                                ]),
                            ),
                            (
                                "operation",
                                Map(&[
                                    ("#type", Str("radios")),
                                    ("#title", Map(&[("$t", Str("Access operation to check"))])),
                                    (
                                        "#options",
                                        Map(&[
                                            ("view", Map(&[("$t", Str("View"))])),
                                            ("update", Map(&[("$t", Str("Edit"))])),
                                            ("delete", Map(&[("$t", Str("Delete"))])),
                                        ]),
                                    ),
                                    ("#default_value", Str("view")),
                                    (
                                        "#states",
                                        Map(&[(
                                            "visible",
                                            Map(&[(
                                                ":input[name=\"options[validate][options][entity---path_alias][access]\"]",
                                                Map(&[("checked", Bool(true))]),
                                            )]),
                                        )]),
                                    ),
                                ]),
                            ),
                            (
                                "multiple",
                                Map(&[
                                    ("#type", Str("radios")),
                                    ("#title", Map(&[("$t", Str("Multiple arguments"))])),
                                    (
                                        "#options",
                                        List(&[
                                            Map(&[
                                                ("$t", Str("Single ID")),
                                                (
                                                    "$args",
                                                    Map(&[(
                                                        "%type",
                                                        Map(&[("$t", Str("URL alias"))]),
                                                    )]),
                                                ),
                                            ]),
                                            Map(&[
                                                ("$t", Str("One or more IDs separated by , or +")),
                                                (
                                                    "$args",
                                                    Map(&[(
                                                        "%type",
                                                        Map(&[("$t", Str("URL alias"))]),
                                                    )]),
                                                ),
                                            ]),
                                        ]),
                                    ),
                                    ("#default_value", Str("")),
                                ]),
                            ),
                        ]),
                    ),
                    (
                        "entity---action",
                        Map(&[
                            (
                                "#prefix",
                                Str(
                                    "<div id=\"edit-options-validate-options-entity---action-wrapper\">",
                                ),
                            ),
                            ("#suffix", Str("</div>")),
                            ("#type", Str("item")),
                            ("#input", Bool(true)),
                            (
                                "#states",
                                Map(&[(
                                    "visible",
                                    Map(&[
                                        (
                                            ":input[name=\"options[specify_validation]\"]",
                                            Map(&[("checked", Bool(true))]),
                                        ),
                                        (
                                            ":input[name=\"options[validate][type]\"]",
                                            Map(&[("value", Str("entity---action"))]),
                                        ),
                                    ]),
                                )]),
                            ),
                            ("#id", Str("edit-options-validate-options-entity---action")),
                            ("#default_value", List(&[])),
                            (
                                "access",
                                Map(&[
                                    ("#type", Str("checkbox")),
                                    (
                                        "#title",
                                        Map(&[
                                            ("$t", Str("Validate user has access to the %name")),
                                            (
                                                "$args",
                                                Map(&[("%name", Map(&[("$t", Str("Action"))]))]),
                                            ),
                                        ]),
                                    ),
                                    ("#default_value", Bool(false)),
                                ]),
                            ),
                            (
                                "operation",
                                Map(&[
                                    ("#type", Str("radios")),
                                    ("#title", Map(&[("$t", Str("Access operation to check"))])),
                                    (
                                        "#options",
                                        Map(&[
                                            ("view", Map(&[("$t", Str("View"))])),
                                            ("update", Map(&[("$t", Str("Edit"))])),
                                            ("delete", Map(&[("$t", Str("Delete"))])),
                                        ]),
                                    ),
                                    ("#default_value", Str("view")),
                                    (
                                        "#states",
                                        Map(&[(
                                            "visible",
                                            Map(&[(
                                                ":input[name=\"options[validate][options][entity---action][access]\"]",
                                                Map(&[("checked", Bool(true))]),
                                            )]),
                                        )]),
                                    ),
                                ]),
                            ),
                            (
                                "multiple",
                                Map(&[
                                    ("#type", Str("radios")),
                                    ("#title", Map(&[("$t", Str("Multiple arguments"))])),
                                    (
                                        "#options",
                                        List(&[
                                            Map(&[
                                                ("$t", Str("Single ID")),
                                                (
                                                    "$args",
                                                    Map(&[(
                                                        "%type",
                                                        Map(&[("$t", Str("Action"))]),
                                                    )]),
                                                ),
                                            ]),
                                            Map(&[
                                                ("$t", Str("One or more IDs separated by , or +")),
                                                (
                                                    "$args",
                                                    Map(&[(
                                                        "%type",
                                                        Map(&[("$t", Str("Action"))]),
                                                    )]),
                                                ),
                                            ]),
                                        ]),
                                    ),
                                    ("#default_value", Str("")),
                                ]),
                            ),
                        ]),
                    ),
                    (
                        "entity---menu",
                        Map(&[
                            (
                                "#prefix",
                                Str(
                                    "<div id=\"edit-options-validate-options-entity---menu-wrapper\">",
                                ),
                            ),
                            ("#suffix", Str("</div>")),
                            ("#type", Str("item")),
                            ("#input", Bool(true)),
                            (
                                "#states",
                                Map(&[(
                                    "visible",
                                    Map(&[
                                        (
                                            ":input[name=\"options[specify_validation]\"]",
                                            Map(&[("checked", Bool(true))]),
                                        ),
                                        (
                                            ":input[name=\"options[validate][type]\"]",
                                            Map(&[("value", Str("entity---menu"))]),
                                        ),
                                    ]),
                                )]),
                            ),
                            ("#id", Str("edit-options-validate-options-entity---menu")),
                            ("#default_value", List(&[])),
                            (
                                "access",
                                Map(&[
                                    ("#type", Str("checkbox")),
                                    (
                                        "#title",
                                        Map(&[
                                            ("$t", Str("Validate user has access to the %name")),
                                            (
                                                "$args",
                                                Map(&[("%name", Map(&[("$t", Str("Menu"))]))]),
                                            ),
                                        ]),
                                    ),
                                    ("#default_value", Bool(false)),
                                ]),
                            ),
                            (
                                "operation",
                                Map(&[
                                    ("#type", Str("radios")),
                                    ("#title", Map(&[("$t", Str("Access operation to check"))])),
                                    (
                                        "#options",
                                        Map(&[
                                            ("view", Map(&[("$t", Str("View"))])),
                                            ("update", Map(&[("$t", Str("Edit"))])),
                                            ("delete", Map(&[("$t", Str("Delete"))])),
                                        ]),
                                    ),
                                    ("#default_value", Str("view")),
                                    (
                                        "#states",
                                        Map(&[(
                                            "visible",
                                            Map(&[(
                                                ":input[name=\"options[validate][options][entity---menu][access]\"]",
                                                Map(&[("checked", Bool(true))]),
                                            )]),
                                        )]),
                                    ),
                                ]),
                            ),
                            (
                                "multiple",
                                Map(&[
                                    ("#type", Str("radios")),
                                    ("#title", Map(&[("$t", Str("Multiple arguments"))])),
                                    (
                                        "#options",
                                        List(&[
                                            Map(&[
                                                ("$t", Str("Single ID")),
                                                (
                                                    "$args",
                                                    Map(&[("%type", Map(&[("$t", Str("Menu"))]))]),
                                                ),
                                            ]),
                                            Map(&[
                                                ("$t", Str("One or more IDs separated by , or +")),
                                                (
                                                    "$args",
                                                    Map(&[("%type", Map(&[("$t", Str("Menu"))]))]),
                                                ),
                                            ]),
                                        ]),
                                    ),
                                    ("#default_value", Str("")),
                                ]),
                            ),
                        ]),
                    ),
                    (
                        "entity---taxonomy_vocabulary",
                        Map(&[
                            (
                                "#prefix",
                                Str(
                                    "<div id=\"edit-options-validate-options-entity---taxonomy_vocabulary-wrapper\">",
                                ),
                            ),
                            ("#suffix", Str("</div>")),
                            ("#type", Str("item")),
                            ("#input", Bool(true)),
                            (
                                "#states",
                                Map(&[(
                                    "visible",
                                    Map(&[
                                        (
                                            ":input[name=\"options[specify_validation]\"]",
                                            Map(&[("checked", Bool(true))]),
                                        ),
                                        (
                                            ":input[name=\"options[validate][type]\"]",
                                            Map(&[("value", Str("entity---taxonomy_vocabulary"))]),
                                        ),
                                    ]),
                                )]),
                            ),
                            (
                                "#id",
                                Str("edit-options-validate-options-entity---taxonomy_vocabulary"),
                            ),
                            ("#default_value", List(&[])),
                            (
                                "access",
                                Map(&[
                                    ("#type", Str("checkbox")),
                                    (
                                        "#title",
                                        Map(&[
                                            ("$t", Str("Validate user has access to the %name")),
                                            (
                                                "$args",
                                                Map(&[(
                                                    "%name",
                                                    Map(&[("$t", Str("Taxonomy vocabulary"))]),
                                                )]),
                                            ),
                                        ]),
                                    ),
                                    ("#default_value", Bool(false)),
                                ]),
                            ),
                            (
                                "operation",
                                Map(&[
                                    ("#type", Str("radios")),
                                    ("#title", Map(&[("$t", Str("Access operation to check"))])),
                                    (
                                        "#options",
                                        Map(&[
                                            ("view", Map(&[("$t", Str("View"))])),
                                            ("update", Map(&[("$t", Str("Edit"))])),
                                            ("delete", Map(&[("$t", Str("Delete"))])),
                                        ]),
                                    ),
                                    ("#default_value", Str("view")),
                                    (
                                        "#states",
                                        Map(&[(
                                            "visible",
                                            Map(&[(
                                                ":input[name=\"options[validate][options][entity---taxonomy_vocabulary][access]\"]",
                                                Map(&[("checked", Bool(true))]),
                                            )]),
                                        )]),
                                    ),
                                ]),
                            ),
                            (
                                "multiple",
                                Map(&[
                                    ("#type", Str("radios")),
                                    ("#title", Map(&[("$t", Str("Multiple arguments"))])),
                                    (
                                        "#options",
                                        List(&[
                                            Map(&[
                                                ("$t", Str("Single ID")),
                                                (
                                                    "$args",
                                                    Map(&[(
                                                        "%type",
                                                        Map(&[("$t", Str("Taxonomy vocabulary"))]),
                                                    )]),
                                                ),
                                            ]),
                                            Map(&[
                                                ("$t", Str("One or more IDs separated by , or +")),
                                                (
                                                    "$args",
                                                    Map(&[(
                                                        "%type",
                                                        Map(&[("$t", Str("Taxonomy vocabulary"))]),
                                                    )]),
                                                ),
                                            ]),
                                        ]),
                                    ),
                                    ("#default_value", Str("")),
                                ]),
                            ),
                        ]),
                    ),
                    (
                        "entity---taxonomy_term",
                        Map(&[
                            (
                                "#prefix",
                                Str(
                                    "<div id=\"edit-options-validate-options-entity---taxonomy_term-wrapper\">",
                                ),
                            ),
                            ("#suffix", Str("</div>")),
                            ("#type", Str("item")),
                            ("#input", Bool(true)),
                            (
                                "#states",
                                Map(&[(
                                    "visible",
                                    Map(&[
                                        (
                                            ":input[name=\"options[specify_validation]\"]",
                                            Map(&[("checked", Bool(true))]),
                                        ),
                                        (
                                            ":input[name=\"options[validate][type]\"]",
                                            Map(&[("value", Str("entity---taxonomy_term"))]),
                                        ),
                                    ]),
                                )]),
                            ),
                            (
                                "#id",
                                Str("edit-options-validate-options-entity---taxonomy_term"),
                            ),
                            ("#default_value", List(&[])),
                            (
                                "bundles",
                                Map(&[
                                    ("#title", Str("Vocabulary")),
                                    ("#default_value", List(&[])),
                                    ("#type", Str("checkboxes")),
                                    ("#options", List(&[])),
                                    (
                                        "#description",
                                        Map(&[(
                                            "$t",
                                            Str("If none are selected, all are allowed."),
                                        )]),
                                    ),
                                ]),
                            ),
                            (
                                "access",
                                Map(&[
                                    ("#type", Str("checkbox")),
                                    (
                                        "#title",
                                        Map(&[
                                            ("$t", Str("Validate user has access to the %name")),
                                            (
                                                "$args",
                                                Map(&[(
                                                    "%name",
                                                    Map(&[("$t", Str("Taxonomy term"))]),
                                                )]),
                                            ),
                                        ]),
                                    ),
                                    ("#default_value", Bool(false)),
                                ]),
                            ),
                            (
                                "operation",
                                Map(&[
                                    ("#type", Str("radios")),
                                    ("#title", Map(&[("$t", Str("Access operation to check"))])),
                                    (
                                        "#options",
                                        Map(&[
                                            ("view", Map(&[("$t", Str("View"))])),
                                            ("update", Map(&[("$t", Str("Edit"))])),
                                            ("delete", Map(&[("$t", Str("Delete"))])),
                                        ]),
                                    ),
                                    ("#default_value", Str("view")),
                                    (
                                        "#states",
                                        Map(&[(
                                            "visible",
                                            Map(&[(
                                                ":input[name=\"options[validate][options][entity---taxonomy_term][access]\"]",
                                                Map(&[("checked", Bool(true))]),
                                            )]),
                                        )]),
                                    ),
                                ]),
                            ),
                            (
                                "multiple",
                                Map(&[
                                    ("#type", Str("radios")),
                                    ("#title", Map(&[("$t", Str("Multiple arguments"))])),
                                    (
                                        "#options",
                                        List(&[
                                            Map(&[
                                                ("$t", Str("Single ID")),
                                                (
                                                    "$args",
                                                    Map(&[(
                                                        "%type",
                                                        Map(&[("$t", Str("Taxonomy term"))]),
                                                    )]),
                                                ),
                                            ]),
                                            Map(&[
                                                ("$t", Str("One or more IDs separated by , or +")),
                                                (
                                                    "$args",
                                                    Map(&[(
                                                        "%type",
                                                        Map(&[("$t", Str("Taxonomy term"))]),
                                                    )]),
                                                ),
                                            ]),
                                        ]),
                                    ),
                                    ("#default_value", Str("")),
                                ]),
                            ),
                        ]),
                    ),
                    (
                        "entity---user_role",
                        Map(&[
                            (
                                "#prefix",
                                Str(
                                    "<div id=\"edit-options-validate-options-entity---user_role-wrapper\">",
                                ),
                            ),
                            ("#suffix", Str("</div>")),
                            ("#type", Str("item")),
                            ("#input", Bool(true)),
                            (
                                "#states",
                                Map(&[(
                                    "visible",
                                    Map(&[
                                        (
                                            ":input[name=\"options[specify_validation]\"]",
                                            Map(&[("checked", Bool(true))]),
                                        ),
                                        (
                                            ":input[name=\"options[validate][type]\"]",
                                            Map(&[("value", Str("entity---user_role"))]),
                                        ),
                                    ]),
                                )]),
                            ),
                            (
                                "#id",
                                Str("edit-options-validate-options-entity---user_role"),
                            ),
                            ("#default_value", List(&[])),
                            (
                                "access",
                                Map(&[
                                    ("#type", Str("checkbox")),
                                    (
                                        "#title",
                                        Map(&[
                                            ("$t", Str("Validate user has access to the %name")),
                                            (
                                                "$args",
                                                Map(&[("%name", Map(&[("$t", Str("Role"))]))]),
                                            ),
                                        ]),
                                    ),
                                    ("#default_value", Bool(false)),
                                ]),
                            ),
                            (
                                "operation",
                                Map(&[
                                    ("#type", Str("radios")),
                                    ("#title", Map(&[("$t", Str("Access operation to check"))])),
                                    (
                                        "#options",
                                        Map(&[
                                            ("view", Map(&[("$t", Str("View"))])),
                                            ("update", Map(&[("$t", Str("Edit"))])),
                                            ("delete", Map(&[("$t", Str("Delete"))])),
                                        ]),
                                    ),
                                    ("#default_value", Str("view")),
                                    (
                                        "#states",
                                        Map(&[(
                                            "visible",
                                            Map(&[(
                                                ":input[name=\"options[validate][options][entity---user_role][access]\"]",
                                                Map(&[("checked", Bool(true))]),
                                            )]),
                                        )]),
                                    ),
                                ]),
                            ),
                            (
                                "multiple",
                                Map(&[
                                    ("#type", Str("radios")),
                                    ("#title", Map(&[("$t", Str("Multiple arguments"))])),
                                    (
                                        "#options",
                                        List(&[
                                            Map(&[
                                                ("$t", Str("Single ID")),
                                                (
                                                    "$args",
                                                    Map(&[("%type", Map(&[("$t", Str("Role"))]))]),
                                                ),
                                            ]),
                                            Map(&[
                                                ("$t", Str("One or more IDs separated by , or +")),
                                                (
                                                    "$args",
                                                    Map(&[("%type", Map(&[("$t", Str("Role"))]))]),
                                                ),
                                            ]),
                                        ]),
                                    ),
                                    ("#default_value", Str("")),
                                ]),
                            ),
                        ]),
                    ),
                    (
                        "entity---user",
                        Map(&[
                            (
                                "#prefix",
                                Str(
                                    "<div id=\"edit-options-validate-options-entity---user-wrapper\">",
                                ),
                            ),
                            ("#suffix", Str("</div>")),
                            ("#type", Str("item")),
                            ("#input", Bool(true)),
                            (
                                "#states",
                                Map(&[(
                                    "visible",
                                    Map(&[
                                        (
                                            ":input[name=\"options[specify_validation]\"]",
                                            Map(&[("checked", Bool(true))]),
                                        ),
                                        (
                                            ":input[name=\"options[validate][type]\"]",
                                            Map(&[("value", Str("entity---user"))]),
                                        ),
                                    ]),
                                )]),
                            ),
                            ("#id", Str("edit-options-validate-options-entity---user")),
                            ("#default_value", List(&[])),
                            (
                                "access",
                                Map(&[
                                    ("#type", Str("checkbox")),
                                    (
                                        "#title",
                                        Map(&[
                                            ("$t", Str("Validate user has access to the %name")),
                                            (
                                                "$args",
                                                Map(&[("%name", Map(&[("$t", Str("User"))]))]),
                                            ),
                                        ]),
                                    ),
                                    ("#default_value", Bool(false)),
                                ]),
                            ),
                            (
                                "operation",
                                Map(&[
                                    ("#type", Str("radios")),
                                    ("#title", Map(&[("$t", Str("Access operation to check"))])),
                                    (
                                        "#options",
                                        Map(&[
                                            ("view", Map(&[("$t", Str("View"))])),
                                            ("update", Map(&[("$t", Str("Edit"))])),
                                            ("delete", Map(&[("$t", Str("Delete"))])),
                                        ]),
                                    ),
                                    ("#default_value", Str("view")),
                                    (
                                        "#states",
                                        Map(&[(
                                            "visible",
                                            Map(&[(
                                                ":input[name=\"options[validate][options][entity---user][access]\"]",
                                                Map(&[("checked", Bool(true))]),
                                            )]),
                                        )]),
                                    ),
                                ]),
                            ),
                            (
                                "multiple",
                                Map(&[
                                    ("#type", Str("radios")),
                                    ("#title", Map(&[("$t", Str("Multiple arguments"))])),
                                    (
                                        "#options",
                                        List(&[
                                            Map(&[
                                                ("$t", Str("Single ID")),
                                                (
                                                    "$args",
                                                    Map(&[("%type", Map(&[("$t", Str("User"))]))]),
                                                ),
                                            ]),
                                            Map(&[
                                                ("$t", Str("One or more IDs separated by , or +")),
                                                (
                                                    "$args",
                                                    Map(&[("%type", Map(&[("$t", Str("User"))]))]),
                                                ),
                                            ]),
                                        ]),
                                    ),
                                    ("#default_value", Str("")),
                                ]),
                            ),
                            (
                                "restrict_roles",
                                Map(&[
                                    ("#type", Str("checkbox")),
                                    ("#title", Map(&[("$t", Str("Restrict user based on role"))])),
                                    ("#default_value", Bool(false)),
                                ]),
                            ),
                            (
                                "roles",
                                Map(&[
                                    ("#type", Str("checkboxes")),
                                    (
                                        "#title",
                                        Map(&[("$t", Str("Restrict to the selected roles"))]),
                                    ),
                                    (
                                        "#options",
                                        Map(&[
                                            ("authenticated", Str("Authenticated user")),
                                            ("content_editor", Str("Content editor")),
                                            ("administrator", Str("Administrator")),
                                        ]),
                                    ),
                                    ("#default_value", List(&[])),
                                    (
                                        "#description",
                                        Map(&[(
                                            "$t",
                                            Str(
                                                "If no roles are selected, users from any role will be allowed.",
                                            ),
                                        )]),
                                    ),
                                    (
                                        "#states",
                                        Map(&[(
                                            "visible",
                                            Map(&[(
                                                ":input[name=\"options[validate][options][entity---user][restrict_roles]\"]",
                                                Map(&[("checked", Bool(true))]),
                                            )]),
                                        )]),
                                    ),
                                ]),
                            ),
                        ]),
                    ),
                    (
                        "entity---view",
                        Map(&[
                            (
                                "#prefix",
                                Str(
                                    "<div id=\"edit-options-validate-options-entity---view-wrapper\">",
                                ),
                            ),
                            ("#suffix", Str("</div>")),
                            ("#type", Str("item")),
                            ("#input", Bool(true)),
                            (
                                "#states",
                                Map(&[(
                                    "visible",
                                    Map(&[
                                        (
                                            ":input[name=\"options[specify_validation]\"]",
                                            Map(&[("checked", Bool(true))]),
                                        ),
                                        (
                                            ":input[name=\"options[validate][type]\"]",
                                            Map(&[("value", Str("entity---view"))]),
                                        ),
                                    ]),
                                )]),
                            ),
                            ("#id", Str("edit-options-validate-options-entity---view")),
                            ("#default_value", List(&[])),
                            (
                                "access",
                                Map(&[
                                    ("#type", Str("checkbox")),
                                    (
                                        "#title",
                                        Map(&[
                                            ("$t", Str("Validate user has access to the %name")),
                                            (
                                                "$args",
                                                Map(&[("%name", Map(&[("$t", Str("View"))]))]),
                                            ),
                                        ]),
                                    ),
                                    ("#default_value", Bool(false)),
                                ]),
                            ),
                            (
                                "operation",
                                Map(&[
                                    ("#type", Str("radios")),
                                    ("#title", Map(&[("$t", Str("Access operation to check"))])),
                                    (
                                        "#options",
                                        Map(&[
                                            ("view", Map(&[("$t", Str("View"))])),
                                            ("update", Map(&[("$t", Str("Edit"))])),
                                            ("delete", Map(&[("$t", Str("Delete"))])),
                                        ]),
                                    ),
                                    ("#default_value", Str("view")),
                                    (
                                        "#states",
                                        Map(&[(
                                            "visible",
                                            Map(&[(
                                                ":input[name=\"options[validate][options][entity---view][access]\"]",
                                                Map(&[("checked", Bool(true))]),
                                            )]),
                                        )]),
                                    ),
                                ]),
                            ),
                            (
                                "multiple",
                                Map(&[
                                    ("#type", Str("radios")),
                                    ("#title", Map(&[("$t", Str("Multiple arguments"))])),
                                    (
                                        "#options",
                                        List(&[
                                            Map(&[
                                                ("$t", Str("Single ID")),
                                                (
                                                    "$args",
                                                    Map(&[("%type", Map(&[("$t", Str("View"))]))]),
                                                ),
                                            ]),
                                            Map(&[
                                                ("$t", Str("One or more IDs separated by , or +")),
                                                (
                                                    "$args",
                                                    Map(&[("%type", Map(&[("$t", Str("View"))]))]),
                                                ),
                                            ]),
                                        ]),
                                    ),
                                    ("#default_value", Str("")),
                                ]),
                            ),
                        ]),
                    ),
                    (
                        "entity---design_token",
                        Map(&[
                            (
                                "#prefix",
                                Str(
                                    "<div id=\"edit-options-validate-options-entity---design_token-wrapper\">",
                                ),
                            ),
                            ("#suffix", Str("</div>")),
                            ("#type", Str("item")),
                            ("#input", Bool(true)),
                            (
                                "#states",
                                Map(&[(
                                    "visible",
                                    Map(&[
                                        (
                                            ":input[name=\"options[specify_validation]\"]",
                                            Map(&[("checked", Bool(true))]),
                                        ),
                                        (
                                            ":input[name=\"options[validate][type]\"]",
                                            Map(&[("value", Str("entity---design_token"))]),
                                        ),
                                    ]),
                                )]),
                            ),
                            (
                                "#id",
                                Str("edit-options-validate-options-entity---design_token"),
                            ),
                            ("#default_value", List(&[])),
                            (
                                "access",
                                Map(&[
                                    ("#type", Str("checkbox")),
                                    (
                                        "#title",
                                        Map(&[
                                            ("$t", Str("Validate user has access to the %name")),
                                            (
                                                "$args",
                                                Map(&[(
                                                    "%name",
                                                    Map(&[("$t", Str("Design token"))]),
                                                )]),
                                            ),
                                        ]),
                                    ),
                                    ("#default_value", Bool(false)),
                                ]),
                            ),
                            (
                                "operation",
                                Map(&[
                                    ("#type", Str("radios")),
                                    ("#title", Map(&[("$t", Str("Access operation to check"))])),
                                    (
                                        "#options",
                                        Map(&[
                                            ("view", Map(&[("$t", Str("View"))])),
                                            ("update", Map(&[("$t", Str("Edit"))])),
                                            ("delete", Map(&[("$t", Str("Delete"))])),
                                        ]),
                                    ),
                                    ("#default_value", Str("view")),
                                    (
                                        "#states",
                                        Map(&[(
                                            "visible",
                                            Map(&[(
                                                ":input[name=\"options[validate][options][entity---design_token][access]\"]",
                                                Map(&[("checked", Bool(true))]),
                                            )]),
                                        )]),
                                    ),
                                ]),
                            ),
                            (
                                "multiple",
                                Map(&[
                                    ("#type", Str("radios")),
                                    ("#title", Map(&[("$t", Str("Multiple arguments"))])),
                                    (
                                        "#options",
                                        List(&[
                                            Map(&[
                                                ("$t", Str("Single ID")),
                                                (
                                                    "$args",
                                                    Map(&[(
                                                        "%type",
                                                        Map(&[("$t", Str("Design token"))]),
                                                    )]),
                                                ),
                                            ]),
                                            Map(&[
                                                ("$t", Str("One or more IDs separated by , or +")),
                                                (
                                                    "$args",
                                                    Map(&[(
                                                        "%type",
                                                        Map(&[("$t", Str("Design token"))]),
                                                    )]),
                                                ),
                                            ]),
                                        ]),
                                    ),
                                    ("#default_value", Str("")),
                                ]),
                            ),
                        ]),
                    ),
                    (
                        "entity---base_field_override",
                        Map(&[
                            (
                                "#prefix",
                                Str(
                                    "<div id=\"edit-options-validate-options-entity---base_field_override-wrapper\">",
                                ),
                            ),
                            ("#suffix", Str("</div>")),
                            ("#type", Str("item")),
                            ("#input", Bool(true)),
                            (
                                "#states",
                                Map(&[(
                                    "visible",
                                    Map(&[
                                        (
                                            ":input[name=\"options[specify_validation]\"]",
                                            Map(&[("checked", Bool(true))]),
                                        ),
                                        (
                                            ":input[name=\"options[validate][type]\"]",
                                            Map(&[("value", Str("entity---base_field_override"))]),
                                        ),
                                    ]),
                                )]),
                            ),
                            (
                                "#id",
                                Str("edit-options-validate-options-entity---base_field_override"),
                            ),
                            ("#default_value", List(&[])),
                            (
                                "access",
                                Map(&[
                                    ("#type", Str("checkbox")),
                                    (
                                        "#title",
                                        Map(&[
                                            ("$t", Str("Validate user has access to the %name")),
                                            (
                                                "$args",
                                                Map(&[(
                                                    "%name",
                                                    Map(&[("$t", Str("Base field override"))]),
                                                )]),
                                            ),
                                        ]),
                                    ),
                                    ("#default_value", Bool(false)),
                                ]),
                            ),
                            (
                                "operation",
                                Map(&[
                                    ("#type", Str("radios")),
                                    ("#title", Map(&[("$t", Str("Access operation to check"))])),
                                    (
                                        "#options",
                                        Map(&[
                                            ("view", Map(&[("$t", Str("View"))])),
                                            ("update", Map(&[("$t", Str("Edit"))])),
                                            ("delete", Map(&[("$t", Str("Delete"))])),
                                        ]),
                                    ),
                                    ("#default_value", Str("view")),
                                    (
                                        "#states",
                                        Map(&[(
                                            "visible",
                                            Map(&[(
                                                ":input[name=\"options[validate][options][entity---base_field_override][access]\"]",
                                                Map(&[("checked", Bool(true))]),
                                            )]),
                                        )]),
                                    ),
                                ]),
                            ),
                            (
                                "multiple",
                                Map(&[
                                    ("#type", Str("radios")),
                                    ("#title", Map(&[("$t", Str("Multiple arguments"))])),
                                    (
                                        "#options",
                                        List(&[
                                            Map(&[
                                                ("$t", Str("Single ID")),
                                                (
                                                    "$args",
                                                    Map(&[(
                                                        "%type",
                                                        Map(&[("$t", Str("Base field override"))]),
                                                    )]),
                                                ),
                                            ]),
                                            Map(&[
                                                ("$t", Str("One or more IDs separated by , or +")),
                                                (
                                                    "$args",
                                                    Map(&[(
                                                        "%type",
                                                        Map(&[("$t", Str("Base field override"))]),
                                                    )]),
                                                ),
                                            ]),
                                        ]),
                                    ),
                                    ("#default_value", Str("")),
                                ]),
                            ),
                        ]),
                    ),
                    (
                        "entity---entity_view_mode",
                        Map(&[
                            (
                                "#prefix",
                                Str(
                                    "<div id=\"edit-options-validate-options-entity---entity_view_mode-wrapper\">",
                                ),
                            ),
                            ("#suffix", Str("</div>")),
                            ("#type", Str("item")),
                            ("#input", Bool(true)),
                            (
                                "#states",
                                Map(&[(
                                    "visible",
                                    Map(&[
                                        (
                                            ":input[name=\"options[specify_validation]\"]",
                                            Map(&[("checked", Bool(true))]),
                                        ),
                                        (
                                            ":input[name=\"options[validate][type]\"]",
                                            Map(&[("value", Str("entity---entity_view_mode"))]),
                                        ),
                                    ]),
                                )]),
                            ),
                            (
                                "#id",
                                Str("edit-options-validate-options-entity---entity_view_mode"),
                            ),
                            ("#default_value", List(&[])),
                            (
                                "access",
                                Map(&[
                                    ("#type", Str("checkbox")),
                                    (
                                        "#title",
                                        Map(&[
                                            ("$t", Str("Validate user has access to the %name")),
                                            (
                                                "$args",
                                                Map(&[("%name", Map(&[("$t", Str("View mode"))]))]),
                                            ),
                                        ]),
                                    ),
                                    ("#default_value", Bool(false)),
                                ]),
                            ),
                            (
                                "operation",
                                Map(&[
                                    ("#type", Str("radios")),
                                    ("#title", Map(&[("$t", Str("Access operation to check"))])),
                                    (
                                        "#options",
                                        Map(&[
                                            ("view", Map(&[("$t", Str("View"))])),
                                            ("update", Map(&[("$t", Str("Edit"))])),
                                            ("delete", Map(&[("$t", Str("Delete"))])),
                                        ]),
                                    ),
                                    ("#default_value", Str("view")),
                                    (
                                        "#states",
                                        Map(&[(
                                            "visible",
                                            Map(&[(
                                                ":input[name=\"options[validate][options][entity---entity_view_mode][access]\"]",
                                                Map(&[("checked", Bool(true))]),
                                            )]),
                                        )]),
                                    ),
                                ]),
                            ),
                            (
                                "multiple",
                                Map(&[
                                    ("#type", Str("radios")),
                                    ("#title", Map(&[("$t", Str("Multiple arguments"))])),
                                    (
                                        "#options",
                                        List(&[
                                            Map(&[
                                                ("$t", Str("Single ID")),
                                                (
                                                    "$args",
                                                    Map(&[(
                                                        "%type",
                                                        Map(&[("$t", Str("View mode"))]),
                                                    )]),
                                                ),
                                            ]),
                                            Map(&[
                                                ("$t", Str("One or more IDs separated by , or +")),
                                                (
                                                    "$args",
                                                    Map(&[(
                                                        "%type",
                                                        Map(&[("$t", Str("View mode"))]),
                                                    )]),
                                                ),
                                            ]),
                                        ]),
                                    ),
                                    ("#default_value", Str("")),
                                ]),
                            ),
                        ]),
                    ),
                    (
                        "entity---entity_form_display",
                        Map(&[
                            (
                                "#prefix",
                                Str(
                                    "<div id=\"edit-options-validate-options-entity---entity_form_display-wrapper\">",
                                ),
                            ),
                            ("#suffix", Str("</div>")),
                            ("#type", Str("item")),
                            ("#input", Bool(true)),
                            (
                                "#states",
                                Map(&[(
                                    "visible",
                                    Map(&[
                                        (
                                            ":input[name=\"options[specify_validation]\"]",
                                            Map(&[("checked", Bool(true))]),
                                        ),
                                        (
                                            ":input[name=\"options[validate][type]\"]",
                                            Map(&[("value", Str("entity---entity_form_display"))]),
                                        ),
                                    ]),
                                )]),
                            ),
                            (
                                "#id",
                                Str("edit-options-validate-options-entity---entity_form_display"),
                            ),
                            ("#default_value", List(&[])),
                            (
                                "access",
                                Map(&[
                                    ("#type", Str("checkbox")),
                                    (
                                        "#title",
                                        Map(&[
                                            ("$t", Str("Validate user has access to the %name")),
                                            (
                                                "$args",
                                                Map(&[(
                                                    "%name",
                                                    Map(&[("$t", Str("Entity form display"))]),
                                                )]),
                                            ),
                                        ]),
                                    ),
                                    ("#default_value", Bool(false)),
                                ]),
                            ),
                            (
                                "operation",
                                Map(&[
                                    ("#type", Str("radios")),
                                    ("#title", Map(&[("$t", Str("Access operation to check"))])),
                                    (
                                        "#options",
                                        Map(&[
                                            ("view", Map(&[("$t", Str("View"))])),
                                            ("update", Map(&[("$t", Str("Edit"))])),
                                            ("delete", Map(&[("$t", Str("Delete"))])),
                                        ]),
                                    ),
                                    ("#default_value", Str("view")),
                                    (
                                        "#states",
                                        Map(&[(
                                            "visible",
                                            Map(&[(
                                                ":input[name=\"options[validate][options][entity---entity_form_display][access]\"]",
                                                Map(&[("checked", Bool(true))]),
                                            )]),
                                        )]),
                                    ),
                                ]),
                            ),
                            (
                                "multiple",
                                Map(&[
                                    ("#type", Str("radios")),
                                    ("#title", Map(&[("$t", Str("Multiple arguments"))])),
                                    (
                                        "#options",
                                        List(&[
                                            Map(&[
                                                ("$t", Str("Single ID")),
                                                (
                                                    "$args",
                                                    Map(&[(
                                                        "%type",
                                                        Map(&[("$t", Str("Entity form display"))]),
                                                    )]),
                                                ),
                                            ]),
                                            Map(&[
                                                ("$t", Str("One or more IDs separated by , or +")),
                                                (
                                                    "$args",
                                                    Map(&[(
                                                        "%type",
                                                        Map(&[("$t", Str("Entity form display"))]),
                                                    )]),
                                                ),
                                            ]),
                                        ]),
                                    ),
                                    ("#default_value", Str("")),
                                ]),
                            ),
                        ]),
                    ),
                    (
                        "entity---entity_view_display",
                        Map(&[
                            (
                                "#prefix",
                                Str(
                                    "<div id=\"edit-options-validate-options-entity---entity_view_display-wrapper\">",
                                ),
                            ),
                            ("#suffix", Str("</div>")),
                            ("#type", Str("item")),
                            ("#input", Bool(true)),
                            (
                                "#states",
                                Map(&[(
                                    "visible",
                                    Map(&[
                                        (
                                            ":input[name=\"options[specify_validation]\"]",
                                            Map(&[("checked", Bool(true))]),
                                        ),
                                        (
                                            ":input[name=\"options[validate][type]\"]",
                                            Map(&[("value", Str("entity---entity_view_display"))]),
                                        ),
                                    ]),
                                )]),
                            ),
                            (
                                "#id",
                                Str("edit-options-validate-options-entity---entity_view_display"),
                            ),
                            ("#default_value", List(&[])),
                            (
                                "access",
                                Map(&[
                                    ("#type", Str("checkbox")),
                                    (
                                        "#title",
                                        Map(&[
                                            ("$t", Str("Validate user has access to the %name")),
                                            (
                                                "$args",
                                                Map(&[(
                                                    "%name",
                                                    Map(&[("$t", Str("Entity view display"))]),
                                                )]),
                                            ),
                                        ]),
                                    ),
                                    ("#default_value", Bool(false)),
                                ]),
                            ),
                            (
                                "operation",
                                Map(&[
                                    ("#type", Str("radios")),
                                    ("#title", Map(&[("$t", Str("Access operation to check"))])),
                                    (
                                        "#options",
                                        Map(&[
                                            ("view", Map(&[("$t", Str("View"))])),
                                            ("update", Map(&[("$t", Str("Edit"))])),
                                            ("delete", Map(&[("$t", Str("Delete"))])),
                                        ]),
                                    ),
                                    ("#default_value", Str("view")),
                                    (
                                        "#states",
                                        Map(&[(
                                            "visible",
                                            Map(&[(
                                                ":input[name=\"options[validate][options][entity---entity_view_display][access]\"]",
                                                Map(&[("checked", Bool(true))]),
                                            )]),
                                        )]),
                                    ),
                                ]),
                            ),
                            (
                                "multiple",
                                Map(&[
                                    ("#type", Str("radios")),
                                    ("#title", Map(&[("$t", Str("Multiple arguments"))])),
                                    (
                                        "#options",
                                        List(&[
                                            Map(&[
                                                ("$t", Str("Single ID")),
                                                (
                                                    "$args",
                                                    Map(&[(
                                                        "%type",
                                                        Map(&[("$t", Str("Entity view display"))]),
                                                    )]),
                                                ),
                                            ]),
                                            Map(&[
                                                ("$t", Str("One or more IDs separated by , or +")),
                                                (
                                                    "$args",
                                                    Map(&[(
                                                        "%type",
                                                        Map(&[("$t", Str("Entity view display"))]),
                                                    )]),
                                                ),
                                            ]),
                                        ]),
                                    ),
                                    ("#default_value", Str("")),
                                ]),
                            ),
                        ]),
                    ),
                    (
                        "entity---entity_form_mode",
                        Map(&[
                            (
                                "#prefix",
                                Str(
                                    "<div id=\"edit-options-validate-options-entity---entity_form_mode-wrapper\">",
                                ),
                            ),
                            ("#suffix", Str("</div>")),
                            ("#type", Str("item")),
                            ("#input", Bool(true)),
                            (
                                "#states",
                                Map(&[(
                                    "visible",
                                    Map(&[
                                        (
                                            ":input[name=\"options[specify_validation]\"]",
                                            Map(&[("checked", Bool(true))]),
                                        ),
                                        (
                                            ":input[name=\"options[validate][type]\"]",
                                            Map(&[("value", Str("entity---entity_form_mode"))]),
                                        ),
                                    ]),
                                )]),
                            ),
                            (
                                "#id",
                                Str("edit-options-validate-options-entity---entity_form_mode"),
                            ),
                            ("#default_value", List(&[])),
                            (
                                "access",
                                Map(&[
                                    ("#type", Str("checkbox")),
                                    (
                                        "#title",
                                        Map(&[
                                            ("$t", Str("Validate user has access to the %name")),
                                            (
                                                "$args",
                                                Map(&[("%name", Map(&[("$t", Str("Form mode"))]))]),
                                            ),
                                        ]),
                                    ),
                                    ("#default_value", Bool(false)),
                                ]),
                            ),
                            (
                                "operation",
                                Map(&[
                                    ("#type", Str("radios")),
                                    ("#title", Map(&[("$t", Str("Access operation to check"))])),
                                    (
                                        "#options",
                                        Map(&[
                                            ("view", Map(&[("$t", Str("View"))])),
                                            ("update", Map(&[("$t", Str("Edit"))])),
                                            ("delete", Map(&[("$t", Str("Delete"))])),
                                        ]),
                                    ),
                                    ("#default_value", Str("view")),
                                    (
                                        "#states",
                                        Map(&[(
                                            "visible",
                                            Map(&[(
                                                ":input[name=\"options[validate][options][entity---entity_form_mode][access]\"]",
                                                Map(&[("checked", Bool(true))]),
                                            )]),
                                        )]),
                                    ),
                                ]),
                            ),
                            (
                                "multiple",
                                Map(&[
                                    ("#type", Str("radios")),
                                    ("#title", Map(&[("$t", Str("Multiple arguments"))])),
                                    (
                                        "#options",
                                        List(&[
                                            Map(&[
                                                ("$t", Str("Single ID")),
                                                (
                                                    "$args",
                                                    Map(&[(
                                                        "%type",
                                                        Map(&[("$t", Str("Form mode"))]),
                                                    )]),
                                                ),
                                            ]),
                                            Map(&[
                                                ("$t", Str("One or more IDs separated by , or +")),
                                                (
                                                    "$args",
                                                    Map(&[(
                                                        "%type",
                                                        Map(&[("$t", Str("Form mode"))]),
                                                    )]),
                                                ),
                                            ]),
                                        ]),
                                    ),
                                    ("#default_value", Str("")),
                                ]),
                            ),
                        ]),
                    ),
                    (
                        "entity---date_format",
                        Map(&[
                            (
                                "#prefix",
                                Str(
                                    "<div id=\"edit-options-validate-options-entity---date_format-wrapper\">",
                                ),
                            ),
                            ("#suffix", Str("</div>")),
                            ("#type", Str("item")),
                            ("#input", Bool(true)),
                            (
                                "#states",
                                Map(&[(
                                    "visible",
                                    Map(&[
                                        (
                                            ":input[name=\"options[specify_validation]\"]",
                                            Map(&[("checked", Bool(true))]),
                                        ),
                                        (
                                            ":input[name=\"options[validate][type]\"]",
                                            Map(&[("value", Str("entity---date_format"))]),
                                        ),
                                    ]),
                                )]),
                            ),
                            (
                                "#id",
                                Str("edit-options-validate-options-entity---date_format"),
                            ),
                            ("#default_value", List(&[])),
                            (
                                "access",
                                Map(&[
                                    ("#type", Str("checkbox")),
                                    (
                                        "#title",
                                        Map(&[
                                            ("$t", Str("Validate user has access to the %name")),
                                            (
                                                "$args",
                                                Map(&[(
                                                    "%name",
                                                    Map(&[("$t", Str("Date format"))]),
                                                )]),
                                            ),
                                        ]),
                                    ),
                                    ("#default_value", Bool(false)),
                                ]),
                            ),
                            (
                                "operation",
                                Map(&[
                                    ("#type", Str("radios")),
                                    ("#title", Map(&[("$t", Str("Access operation to check"))])),
                                    (
                                        "#options",
                                        Map(&[
                                            ("view", Map(&[("$t", Str("View"))])),
                                            ("update", Map(&[("$t", Str("Edit"))])),
                                            ("delete", Map(&[("$t", Str("Delete"))])),
                                        ]),
                                    ),
                                    ("#default_value", Str("view")),
                                    (
                                        "#states",
                                        Map(&[(
                                            "visible",
                                            Map(&[(
                                                ":input[name=\"options[validate][options][entity---date_format][access]\"]",
                                                Map(&[("checked", Bool(true))]),
                                            )]),
                                        )]),
                                    ),
                                ]),
                            ),
                            (
                                "multiple",
                                Map(&[
                                    ("#type", Str("radios")),
                                    ("#title", Map(&[("$t", Str("Multiple arguments"))])),
                                    (
                                        "#options",
                                        List(&[
                                            Map(&[
                                                ("$t", Str("Single ID")),
                                                (
                                                    "$args",
                                                    Map(&[(
                                                        "%type",
                                                        Map(&[("$t", Str("Date format"))]),
                                                    )]),
                                                ),
                                            ]),
                                            Map(&[
                                                ("$t", Str("One or more IDs separated by , or +")),
                                                (
                                                    "$args",
                                                    Map(&[(
                                                        "%type",
                                                        Map(&[("$t", Str("Date format"))]),
                                                    )]),
                                                ),
                                            ]),
                                        ]),
                                    ),
                                    ("#default_value", Str("")),
                                ]),
                            ),
                        ]),
                    ),
                    (
                        "numeric",
                        Map(&[
                            (
                                "#prefix",
                                Str("<div id=\"edit-options-validate-options-numeric-wrapper\">"),
                            ),
                            ("#suffix", Str("</div>")),
                            ("#type", Str("item")),
                            ("#input", Bool(true)),
                            (
                                "#states",
                                Map(&[(
                                    "visible",
                                    Map(&[
                                        (
                                            ":input[name=\"options[specify_validation]\"]",
                                            Map(&[("checked", Bool(true))]),
                                        ),
                                        (
                                            ":input[name=\"options[validate][type]\"]",
                                            Map(&[("value", Str("numeric"))]),
                                        ),
                                    ]),
                                )]),
                            ),
                            ("#id", Str("edit-options-validate-options-numeric")),
                            ("#default_value", List(&[])),
                        ]),
                    ),
                    (
                        "none",
                        Map(&[
                            (
                                "#prefix",
                                Str("<div id=\"edit-options-validate-options-none-wrapper\">"),
                            ),
                            ("#suffix", Str("</div>")),
                            ("#type", Str("item")),
                            ("#input", Bool(true)),
                            (
                                "#states",
                                Map(&[(
                                    "visible",
                                    Map(&[
                                        (
                                            ":input[name=\"options[specify_validation]\"]",
                                            Map(&[("checked", Bool(true))]),
                                        ),
                                        (
                                            ":input[name=\"options[validate][type]\"]",
                                            Map(&[("value", Str("none"))]),
                                        ),
                                    ]),
                                )]),
                            ),
                            ("#id", Str("edit-options-validate-options-none")),
                            ("#default_value", List(&[])),
                        ]),
                    ),
                ]),
            ),
            (
                "fail",
                Map(&[
                    ("#type", Str("select")),
                    (
                        "#title",
                        Map(&[(
                            "$t",
                            Str("Action to take if filter value does not validate"),
                        )]),
                    ),
                    ("#default_value", Map(&[("$v", Str("opt.validate.fail"))])),
                    (
                        "#options",
                        Map(&[
                            (
                                "ignore",
                                Map(&[("$t", Str("Display all results for the specified field"))]),
                            ),
                            ("not found", Map(&[("$t", Str("Show \"Page not found\""))])),
                            ("summary", Map(&[("$t", Str("Display a summary"))])),
                            (
                                "empty",
                                Map(&[("$t", Str("Display contents of \"No results found\""))]),
                            ),
                            (
                                "access denied",
                                Map(&[("$t", Str("Display \"Access Denied\""))]),
                            ),
                        ]),
                    ),
                    (
                        "#states",
                        Map(&[(
                            "visible",
                            Map(&[(
                                ":input[name=\"options[specify_validation]\"]",
                                Map(&[("checked", Bool(true))]),
                            )]),
                        )]),
                    ),
                    ("#fieldset", Str("argument_present")),
                ]),
            ),
        ]),
    ),
    (
        "break_phrase",
        Map(&[
            ("#type", Str("checkbox")),
            ("#title", Map(&[("$t", Str("Allow multiple values"))])),
            (
                "#description",
                Map(&[(
                    "$t",
                    Str(
                        "If selected, users can enter multiple values in the form of 1+2+3 (for OR) or 1,2,3 (for AND).",
                    ),
                )]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.break_phrase"))])),
            ("#group", Str("options][more")),
        ]),
    ),
    (
        "not",
        Map(&[
            ("#type", Str("checkbox")),
            ("#title", Map(&[("$t", Str("Exclude"))])),
            (
                "#description",
                Map(&[(
                    "$t",
                    Str(
                        "If selected, the numbers entered for the filter will be excluded rather than limiting the view.",
                    ),
                )]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.not"))])),
            ("#group", Str("options][more")),
        ]),
    ),
]);

const HANDLERS_AREA_TEXT_CUSTOM_DEFAULTS: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("empty", Bool(false)),
    ("tokenize", Bool(false)),
    ("content", Str("")),
]);

const HANDLERS_AREA_TEXT_CUSTOM_FORM: Val = Map(&[
    (
        "#pre_render",
        List(&[
            List(&[
                Str("Drupal\\views\\Plugin\\views\\area\\TextCustom"),
                Str("preRenderAddFieldsetMarkup"),
            ]),
            List(&[
                Str("Drupal\\views\\Plugin\\views\\area\\TextCustom"),
                Str("preRenderAddFieldsetMarkup"),
            ]),
        ]),
    ),
    (
        "fieldsets",
        Map(&[
            ("#type", Str("value")),
            ("#value", List(&[Str("more"), Str("admin_label")])),
        ]),
    ),
    (
        "admin_label",
        Map(&[
            ("#type", Str("details")),
            ("#title", Map(&[("$t", Str("Administrative title"))])),
            ("#weight", Int(150)),
            (
                "admin_label",
                Map(&[
                    ("#type", Str("textfield")),
                    ("#title", Map(&[("$t", Str("Administrative title"))])),
                    (
                        "#description",
                        Map(&[(
                            "$t",
                            Str(
                                "This title will be displayed on the views edit page instead of the default one. This might be useful if you have the same item twice.",
                            ),
                        )]),
                    ),
                    ("#default_value", Map(&[("$v", Str("opt.admin_label"))])),
                    ("#parents", List(&[Str("options"), Str("admin_label")])),
                ]),
            ),
        ]),
    ),
    (
        "more",
        Map(&[
            ("#type", Str("details")),
            ("#title", Map(&[("$t", Str("More"))])),
            ("#weight", Int(200)),
            ("#optional", Bool(true)),
        ]),
    ),
    (
        "empty",
        Map(&[
            ("#type", Str("checkbox")),
            (
                "#title",
                Map(&[("$t", Str("Display even if view has no result"))]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.empty"))])),
        ]),
    ),
    (
        "tokenize",
        Map(&[
            ("#type", Str("checkbox")),
            (
                "#title",
                Map(&[("$t", Str("Include tokens from the first row"))]),
            ),
            (
                "#description",
                Map(&[(
                    "$t",
                    Str(
                        "Enable this to use tokens from fields in the first result row, if present. Global tokens (e.g., site name) and contextual argument tokens are always available.",
                    ),
                )]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.tokenize"))])),
        ]),
    ),
    (
        "tokens",
        Map(&[
            ("#type", Str("details")),
            ("#title", Map(&[("$t", Str("Replacement patterns"))])),
            ("#open", Bool(true)),
            ("#id", Str("edit-options-token-help")),
            (
                "#states",
                Map(&[(
                    "visible",
                    Map(&[(
                        ":input[name=\"options[tokenize]\"]",
                        Map(&[("checked", Bool(true))]),
                    )]),
                )]),
            ),
            (
                "help",
                Map(&[(
                    "#markup",
                    Str(
                        "<p>The following tokens are available. You may use Twig syntax in this field.</p>",
                    ),
                )]),
            ),
            (
                "Fields",
                Map(&[(
                    "tokens",
                    Map(&[
                        ("#theme", Str("item_list")),
                        (
                            "#items",
                            List(&[
                                Str("{{ node_bulk_form }} == Content: Node operations bulk form"),
                                Str("{{ title }} == Content: Title"),
                                Str("{{ type }} == Content: Content type"),
                                Str("{{ name }} == User: Name"),
                                Str("{{ status }} == Content: Published"),
                                Str("{{ changed }} == Content: Changed"),
                                Str("{{ operations }} == Content: Operations links"),
                            ]),
                        ),
                    ]),
                )]),
            ),
            (
                "html_help",
                Map(&[(
                    "#markup",
                    Str(
                        "<p>You may include the following allowed HTML tags with these \"Replacement patterns\": <code>&lt;a&gt; &lt;abbr&gt; &lt;acronym&gt; &lt;address&gt; &lt;article&gt; &lt;aside&gt; &lt;b&gt; &lt;bdi&gt; &lt;bdo&gt; &lt;big&gt; &lt;blockquote&gt; &lt;br&gt; &lt;caption&gt; &lt;cite&gt; &lt;code&gt; &lt;col&gt; &lt;colgroup&gt; &lt;command&gt; &lt;dd&gt; &lt;del&gt; &lt;details&gt; &lt;dfn&gt; &lt;div&gt; &lt;dl&gt; &lt;dt&gt; &lt;em&gt; &lt;figcaption&gt; &lt;figure&gt; &lt;footer&gt; &lt;h1&gt; &lt;h2&gt; &lt;h3&gt; &lt;h4&gt; &lt;h5&gt; &lt;h6&gt; &lt;header&gt; &lt;hgroup&gt; &lt;hr&gt; &lt;i&gt; &lt;img&gt; &lt;ins&gt; &lt;kbd&gt; &lt;li&gt; &lt;mark&gt; &lt;menu&gt; &lt;meter&gt; &lt;nav&gt; &lt;ol&gt; &lt;output&gt; &lt;p&gt; &lt;pre&gt; &lt;progress&gt; &lt;q&gt; &lt;rp&gt; &lt;rt&gt; &lt;ruby&gt; &lt;s&gt; &lt;samp&gt; &lt;section&gt; &lt;small&gt; &lt;span&gt; &lt;strong&gt; &lt;sub&gt; &lt;summary&gt; &lt;sup&gt; &lt;table&gt; &lt;tbody&gt; &lt;td&gt; &lt;tfoot&gt; &lt;th&gt; &lt;thead&gt; &lt;time&gt; &lt;tr&gt; &lt;tt&gt; &lt;u&gt; &lt;ul&gt; &lt;var&gt; &lt;wbr&gt;</code></p>",
                    ),
                )]),
            ),
        ]),
    ),
    (
        "global_tokens",
        Map(&[
            ("#type", Str("details")),
            (
                "#title",
                Map(&[("$t", Str("Available global token replacements"))]),
            ),
            (
                "list",
                Map(&[
                    ("#theme", Str("item_list")),
                    (
                        "#items",
                        Map(&[
                            (
                                "site",
                                Map(&[
                                    ("#markup", Str("site")),
                                    (
                                        "children",
                                        Map(&[
                                            (
                                                "name",
                                                Str("[site:name] - Name: The name of the site."),
                                            ),
                                            (
                                                "slogan",
                                                Str(
                                                    "[site:slogan] - Slogan: The slogan of the site.",
                                                ),
                                            ),
                                            (
                                                "mail",
                                                Str(
                                                    "[site:mail] - Email: The administrative email address for the site.",
                                                ),
                                            ),
                                            (
                                                "base-url",
                                                Str(
                                                    "[site:base-url] - Base URL: The base URL of the site, currently: http://vu4-scratch",
                                                ),
                                            ),
                                            (
                                                "base-path",
                                                Str(
                                                    "[site:base-path] - Base path: The base path of the site, currently: ",
                                                ),
                                            ),
                                            (
                                                "url",
                                                Str(
                                                    "[site:url] - URL: The URL of the site's front page with the language prefix, if it exists.",
                                                ),
                                            ),
                                            (
                                                "url-brief",
                                                Str(
                                                    "[site:url-brief] - URL (brief): The URL of the site's front page without the protocol.",
                                                ),
                                            ),
                                            (
                                                "login-url",
                                                Str(
                                                    "[site:login-url] - Login page: The URL of the site's login page.",
                                                ),
                                            ),
                                        ]),
                                    ),
                                ]),
                            ),
                            (
                                "view",
                                Map(&[
                                    ("#markup", Str("view")),
                                    (
                                        "children",
                                        Map(&[
                                            (
                                                "label",
                                                Str("[view:label] - Label: The label of the view."),
                                            ),
                                            (
                                                "description",
                                                Str(
                                                    "[view:description] - Description: The description of the view.",
                                                ),
                                            ),
                                            (
                                                "id",
                                                Str(
                                                    "[view:id] - ID: The machine-readable ID of the view.",
                                                ),
                                            ),
                                            (
                                                "title",
                                                Str(
                                                    "[view:title] - Title: The title of current display of the view.",
                                                ),
                                            ),
                                            ("url", Str("[view:url] - URL: The URL of the view.")),
                                            (
                                                "base-table",
                                                Str(
                                                    "[view:base-table] - Base table: The base table used for this view.",
                                                ),
                                            ),
                                            (
                                                "base-field",
                                                Str(
                                                    "[view:base-field] - Base field: The base field used for this view.",
                                                ),
                                            ),
                                            (
                                                "total-rows",
                                                Str(
                                                    "[view:total-rows] - Total rows: The total amount of results returned from the view. The current display will be used.",
                                                ),
                                            ),
                                            (
                                                "items-per-page",
                                                Str(
                                                    "[view:items-per-page] - Items per page: The number of items per page.",
                                                ),
                                            ),
                                            (
                                                "current-page",
                                                Str(
                                                    "[view:current-page] - Current page: The current page of results the view is on.",
                                                ),
                                            ),
                                            (
                                                "page-count",
                                                Str(
                                                    "[view:page-count] - Page count: The total page count.",
                                                ),
                                            ),
                                        ]),
                                    ),
                                ]),
                            ),
                        ]),
                    ),
                    (
                        "#attributes",
                        Map(&[("class", List(&[Str("global-tokens")]))]),
                    ),
                ]),
            ),
        ]),
    ),
    (
        "content",
        Map(&[
            ("#title", Map(&[("$t", Str("Content"))])),
            ("#type", Str("textarea")),
            (
                "#description",
                Map(&[
                    (
                        "$t",
                        Str(
                            "You may enter data from this view as per the \"Available global token replacements\" above. You may include the following allowed HTML tags: <code>@tags</code>",
                        ),
                    ),
                    (
                        "$args",
                        Map(&[(
                            "@tags",
                            Str(
                                "<a> <abbr> <acronym> <address> <article> <aside> <b> <bdi> <bdo> <big> <blockquote> <br> <caption> <cite> <code> <col> <colgroup> <command> <dd> <del> <details> <dfn> <div> <dl> <dt> <em> <figcaption> <figure> <footer> <h1> <h2> <h3> <h4> <h5> <h6> <header> <hgroup> <hr> <i> <img> <ins> <kbd> <li> <mark> <menu> <meter> <nav> <ol> <output> <p> <pre> <progress> <q> <rp> <rt> <ruby> <s> <samp> <section> <small> <span> <strong> <sub> <summary> <sup> <table> <tbody> <td> <tfoot> <th> <thead> <time> <tr> <tt> <u> <ul> <var> <wbr>",
                            ),
                        )]),
                    ),
                ]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.content"))])),
            ("#rows", Int(6)),
        ]),
    ),
]);

const HANDLERS_AREA_RESULT_DEFAULTS: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("empty", Bool(false)),
    ("content", Str("Displaying @start - @end of @total")),
]);

const HANDLERS_AREA_RESULT_FORM: Val = Map(&[
    (
        "#pre_render",
        List(&[
            List(&[
                Str("Drupal\\views\\Plugin\\views\\area\\Result"),
                Str("preRenderAddFieldsetMarkup"),
            ]),
            List(&[
                Str("Drupal\\views\\Plugin\\views\\area\\Result"),
                Str("preRenderAddFieldsetMarkup"),
            ]),
        ]),
    ),
    (
        "fieldsets",
        Map(&[
            ("#type", Str("value")),
            ("#value", List(&[Str("more"), Str("admin_label")])),
        ]),
    ),
    (
        "admin_label",
        Map(&[
            ("#type", Str("details")),
            ("#title", Map(&[("$t", Str("Administrative title"))])),
            ("#weight", Int(150)),
            (
                "admin_label",
                Map(&[
                    ("#type", Str("textfield")),
                    ("#title", Map(&[("$t", Str("Administrative title"))])),
                    (
                        "#description",
                        Map(&[(
                            "$t",
                            Str(
                                "This title will be displayed on the views edit page instead of the default one. This might be useful if you have the same item twice.",
                            ),
                        )]),
                    ),
                    ("#default_value", Map(&[("$v", Str("opt.admin_label"))])),
                    ("#parents", List(&[Str("options"), Str("admin_label")])),
                ]),
            ),
        ]),
    ),
    (
        "more",
        Map(&[
            ("#type", Str("details")),
            ("#title", Map(&[("$t", Str("More"))])),
            ("#weight", Int(200)),
            ("#optional", Bool(true)),
        ]),
    ),
    (
        "empty",
        Map(&[
            ("#type", Str("checkbox")),
            (
                "#title",
                Map(&[("$t", Str("Display even if view has no result"))]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.empty"))])),
        ]),
    ),
    (
        "content",
        Map(&[
            ("#title", Map(&[("$t", Str("Display"))])),
            ("#type", Str("textarea")),
            ("#rows", Int(3)),
            ("#default_value", Map(&[("$v", Str("opt.content"))])),
            (
                "#description",
                Str(
                    "You may use HTML code in this field. The following tokens are supported:<div class=\"item-list\"><ul><li>@start -- The initial record number in the set.</li><li>@end -- The last record number in the set.</li><li>@total -- The total records in the set.</li><li>@label -- The human-readable name of the view.</li><li>@per_page -- The number of items per page.</li><li>@current_page -- The current page number.</li><li>@current_record_count -- The current page record count.</li><li>@page_count -- The total page count.</li></ul></div>",
                ),
            ),
        ]),
    ),
    (
        "#attached",
        Map(&[(
            "library",
            List(&[Str(rupal_template::library_map::core::DRUPAL_ITEM_LIST)]),
        )]),
    ),
]);

const PLUGINS_ARGUMENT_DEFAULT_TAXONOMY_TID_DEFAULTS: Val = Map(&[
    ("term_page", Bool(true)),
    ("node", Bool(false)),
    ("anyall", Str(",")),
    ("limit", Bool(false)),
    ("vids", List(&[])),
]);

const PLUGINS_ARGUMENT_DEFAULT_TAXONOMY_TID_FORM: Val = Map(&[
    (
        "term_page",
        Map(&[
            ("#type", Str("checkbox")),
            (
                "#title",
                Map(&[("$t", Str("Load default filter from term page"))]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.term_page"))])),
        ]),
    ),
    (
        "node",
        Map(&[
            ("#type", Str("checkbox")),
            (
                "#title",
                Map(&[(
                    "$t",
                    Str(
                        "Load default filter from node page, that's good for related taxonomy blocks",
                    ),
                )]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.node"))])),
        ]),
    ),
    (
        "limit",
        Map(&[
            ("#type", Str("checkbox")),
            ("#title", Map(&[("$t", Str("Limit terms by vocabulary"))])),
            ("#default_value", Map(&[("$v", Str("opt.limit"))])),
            (
                "#states",
                Map(&[(
                    "visible",
                    Map(&[(
                        ":input[name=\"options[argument_default][taxonomy_tid][node]\"]",
                        Map(&[("checked", Bool(true))]),
                    )]),
                )]),
            ),
        ]),
    ),
    (
        "vids",
        Map(&[
            ("#type", Str("checkboxes")),
            ("#title", Map(&[("$t", Str("Vocabularies"))])),
            ("#options", List(&[])),
            ("#default_value", List(&[])),
            (
                "#states",
                Map(&[(
                    "visible",
                    Map(&[
                        (
                            ":input[name=\"options[argument_default][taxonomy_tid][limit]\"]",
                            Map(&[("checked", Bool(true))]),
                        ),
                        (
                            ":input[name=\"options[argument_default][taxonomy_tid][node]\"]",
                            Map(&[("checked", Bool(true))]),
                        ),
                    ]),
                )]),
            ),
        ]),
    ),
    (
        "anyall",
        Map(&[
            ("#type", Str("radios")),
            ("#title", Map(&[("$t", Str("Multiple-value handling"))])),
            ("#default_value", Map(&[("$v", Str("opt.anyall"))])),
            (
                "#options",
                Map(&[
                    (
                        ",",
                        Map(&[("$t", Str("Filter to items that share all terms"))]),
                    ),
                    (
                        "+",
                        Map(&[("$t", Str("Filter to items that share any term"))]),
                    ),
                ]),
            ),
            (
                "#states",
                Map(&[(
                    "visible",
                    Map(&[(
                        ":input[name=\"options[argument_default][taxonomy_tid][node]\"]",
                        Map(&[("checked", Bool(true))]),
                    )]),
                )]),
            ),
        ]),
    ),
]);

const PLUGINS_ARGUMENT_DEFAULT_USER_DEFAULTS: Val = Map(&[("user", Str(""))]);

const PLUGINS_ARGUMENT_DEFAULT_USER_FORM: Val = Map(&[(
    "user",
    Map(&[
        ("#type", Str("checkbox")),
        (
            "#title",
            Map(&[("$t", Str("Also look for a node and use the node author"))]),
        ),
        ("#default_value", Map(&[("$v", Str("opt.user"))])),
    ]),
)]);

const PLUGINS_ARGUMENT_DEFAULT_FIXED_DEFAULTS: Val = Map(&[("argument", Str(""))]);

const PLUGINS_ARGUMENT_DEFAULT_FIXED_FORM: Val = Map(&[(
    "argument",
    Map(&[
        ("#type", Str("textfield")),
        ("#title", Map(&[("$t", Str("Fixed value"))])),
        ("#default_value", Map(&[("$v", Str("opt.argument"))])),
    ]),
)]);

const PLUGINS_ARGUMENT_DEFAULT_QUERY_PARAMETER_DEFAULTS: Val = Map(&[
    ("query_param", Str("")),
    ("fallback", Str("")),
    ("multiple", Str("and")),
]);

const PLUGINS_ARGUMENT_DEFAULT_QUERY_PARAMETER_FORM: Val = Map(&[
    (
        "query_param",
        Map(&[
            ("#type", Str("textfield")),
            ("#title", Map(&[("$t", Str("Query parameter"))])),
            (
                "#description",
                Map(&[("$t", Str("The query parameter to use."))]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.query_param"))])),
        ]),
    ),
    (
        "fallback",
        Map(&[
            ("#type", Str("textfield")),
            ("#title", Map(&[("$t", Str("Fallback value"))])),
            (
                "#description",
                Map(&[(
                    "$t",
                    Str("The fallback value to use when the above query parameter is not present."),
                )]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.fallback"))])),
        ]),
    ),
    (
        "multiple",
        Map(&[
            ("#type", Str("radios")),
            ("#title", Map(&[("$t", Str("Multiple values"))])),
            (
                "#description",
                Map(&[(
                    "$t",
                    Str(
                        "Conjunction to use when handling multiple values. E.g. \"?value[0]=a&value[1]=b\".",
                    ),
                )]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.multiple"))])),
            (
                "#options",
                Map(&[
                    ("and", Map(&[("$t", Str("AND"))])),
                    ("or", Map(&[("$t", Str("OR"))])),
                ]),
            ),
        ]),
    ),
]);

const PLUGINS_ARGUMENT_DEFAULT_RAW_DEFAULTS: Val =
    Map(&[("index", Str("")), ("use_alias", Bool(false))]);

const PLUGINS_ARGUMENT_DEFAULT_RAW_FORM: Val = Map(&[
    (
        "index",
        Map(&[
            ("#type", Str("select")),
            ("#title", Map(&[("$t", Str("Path component"))])),
            ("#default_value", Map(&[("$v", Str("opt.index"))])),
            (
                "#options",
                List(&[
                    Int(1),
                    Int(2),
                    Int(3),
                    Int(4),
                    Int(5),
                    Int(6),
                    Int(7),
                    Int(8),
                    Int(9),
                    Int(10),
                ]),
            ),
            (
                "#description",
                Map(&[(
                    "$t",
                    Str(
                        "The numbering starts from 1, e.g. on the page admin/structure/types, the 3rd path component is \"types\".",
                    ),
                )]),
            ),
        ]),
    ),
    (
        "use_alias",
        Map(&[
            ("#type", Str("checkbox")),
            ("#title", Map(&[("$t", Str("Use path alias"))])),
            ("#default_value", Map(&[("$v", Str("opt.use_alias"))])),
            (
                "#description",
                Map(&[("$t", Str("Use path alias instead of internal path."))]),
            ),
        ]),
    ),
]);

const PLUGINS_ARGUMENT_VALIDATOR_TAXONOMY_TERM_NAME_DEFAULTS: Val = Map(&[
    ("bundles", List(&[])),
    ("access", Bool(false)),
    ("operation", Str("view")),
    ("multiple", Bool(false)),
    ("transform", Bool(false)),
]);

const PLUGINS_ARGUMENT_VALIDATOR_TAXONOMY_TERM_NAME_FORM: Val = Map(&[
    (
        "bundles",
        Map(&[
            ("#title", Str("Vocabulary")),
            ("#default_value", List(&[])),
            ("#type", Str("checkboxes")),
            ("#options", List(&[])),
            (
                "#description",
                Map(&[("$t", Str("If none are selected, all are allowed."))]),
            ),
        ]),
    ),
    (
        "access",
        Map(&[
            ("#type", Str("checkbox")),
            (
                "#title",
                Map(&[
                    ("$t", Str("Validate user has access to the %name")),
                    (
                        "$args",
                        Map(&[("%name", Map(&[("$t", Str("Taxonomy term"))]))]),
                    ),
                ]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.access"))])),
        ]),
    ),
    (
        "operation",
        Map(&[
            ("#type", Str("radios")),
            ("#title", Map(&[("$t", Str("Access operation to check"))])),
            (
                "#options",
                Map(&[
                    ("view", Map(&[("$t", Str("View"))])),
                    ("update", Map(&[("$t", Str("Edit"))])),
                    ("delete", Map(&[("$t", Str("Delete"))])),
                ]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.operation"))])),
            (
                "#states",
                Map(&[(
                    "visible",
                    Map(&[(
                        ":input[name=\"options[validate][options][taxonomy_term_name][access]\"]",
                        Map(&[("checked", Bool(true))]),
                    )]),
                )]),
            ),
        ]),
    ),
    (
        "transform",
        Map(&[
            ("#type", Str("checkbox")),
            (
                "#title",
                Map(&[(
                    "$t",
                    Str("Transform dashes in URL to spaces in term name filter values"),
                )]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.transform"))])),
        ]),
    ),
]);

const PLUGINS_ARGUMENT_VALIDATOR_USER_NAME_DEFAULTS: Val = Map(&[
    ("bundles", List(&[])),
    ("access", Bool(false)),
    ("operation", Str("view")),
    ("multiple", Bool(false)),
    ("restrict_roles", Bool(false)),
    ("roles", List(&[])),
]);

const PLUGINS_ARGUMENT_VALIDATOR_USER_NAME_FORM: Val = Map(&[
    (
        "access",
        Map(&[
            ("#type", Str("checkbox")),
            (
                "#title",
                Map(&[
                    ("$t", Str("Validate user has access to the %name")),
                    ("$args", Map(&[("%name", Map(&[("$t", Str("User"))]))])),
                ]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.access"))])),
        ]),
    ),
    (
        "operation",
        Map(&[
            ("#type", Str("radios")),
            ("#title", Map(&[("$t", Str("Access operation to check"))])),
            (
                "#options",
                Map(&[
                    ("view", Map(&[("$t", Str("View"))])),
                    ("update", Map(&[("$t", Str("Edit"))])),
                    ("delete", Map(&[("$t", Str("Delete"))])),
                ]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.operation"))])),
            (
                "#states",
                Map(&[(
                    "visible",
                    Map(&[(
                        ":input[name=\"options[validate][options][user_name][access]\"]",
                        Map(&[("checked", Bool(true))]),
                    )]),
                )]),
            ),
        ]),
    ),
    (
        "multiple",
        Map(&[
            ("#type", Str("radios")),
            ("#title", Map(&[("$t", Str("Multiple arguments"))])),
            (
                "#options",
                List(&[
                    Map(&[
                        ("$t", Str("Single name")),
                        ("$args", Map(&[("%type", Map(&[("$t", Str("User"))]))])),
                    ]),
                    Map(&[
                        ("$t", Str("One or more names separated by , or +")),
                        ("$args", Map(&[("%type", Map(&[("$t", Str("User"))]))])),
                    ]),
                ]),
            ),
            ("#default_value", Map(&[("$str", Str("opt.multiple"))])),
        ]),
    ),
    (
        "restrict_roles",
        Map(&[
            ("#type", Str("checkbox")),
            ("#title", Map(&[("$t", Str("Restrict user based on role"))])),
            ("#default_value", Map(&[("$v", Str("opt.restrict_roles"))])),
        ]),
    ),
    (
        "roles",
        Map(&[
            ("#type", Str("checkboxes")),
            (
                "#title",
                Map(&[("$t", Str("Restrict to the selected roles"))]),
            ),
            (
                "#options",
                Map(&[
                    ("authenticated", Str("Authenticated user")),
                    ("content_editor", Str("Content editor")),
                    ("administrator", Str("Administrator")),
                ]),
            ),
            ("#default_value", List(&[])),
            (
                "#description",
                Map(&[(
                    "$t",
                    Str("If no roles are selected, users from any role will be allowed."),
                )]),
            ),
            (
                "#states",
                Map(&[(
                    "visible",
                    Map(&[(
                        ":input[name=\"options[validate][options][user_name][restrict_roles]\"]",
                        Map(&[("checked", Bool(true))]),
                    )]),
                )]),
            ),
        ]),
    ),
]);

const PLUGINS_ARGUMENT_VALIDATOR_ENTITY_BLOCK_DEFAULTS: Val = Map(&[
    ("bundles", List(&[])),
    ("access", Bool(false)),
    ("operation", Str("view")),
    ("multiple", Bool(false)),
]);

const PLUGINS_ARGUMENT_VALIDATOR_ENTITY_BLOCK_FORM: Val = Map(&[
    (
        "access",
        Map(&[
            ("#type", Str("checkbox")),
            (
                "#title",
                Map(&[
                    ("$t", Str("Validate user has access to the %name")),
                    ("$args", Map(&[("%name", Map(&[("$t", Str("Block"))]))])),
                ]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.access"))])),
        ]),
    ),
    (
        "operation",
        Map(&[
            ("#type", Str("radios")),
            ("#title", Map(&[("$t", Str("Access operation to check"))])),
            (
                "#options",
                Map(&[
                    ("view", Map(&[("$t", Str("View"))])),
                    ("update", Map(&[("$t", Str("Edit"))])),
                    ("delete", Map(&[("$t", Str("Delete"))])),
                ]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.operation"))])),
            (
                "#states",
                Map(&[(
                    "visible",
                    Map(&[(
                        ":input[name=\"options[validate][options][entity---block][access]\"]",
                        Map(&[("checked", Bool(true))]),
                    )]),
                )]),
            ),
        ]),
    ),
    (
        "multiple",
        Map(&[
            ("#type", Str("radios")),
            ("#title", Map(&[("$t", Str("Multiple arguments"))])),
            (
                "#options",
                List(&[
                    Map(&[
                        ("$t", Str("Single ID")),
                        ("$args", Map(&[("%type", Map(&[("$t", Str("Block"))]))])),
                    ]),
                    Map(&[
                        ("$t", Str("One or more IDs separated by , or +")),
                        ("$args", Map(&[("%type", Map(&[("$t", Str("Block"))]))])),
                    ]),
                ]),
            ),
            ("#default_value", Map(&[("$str", Str("opt.multiple"))])),
        ]),
    ),
]);

const PLUGINS_ARGUMENT_VALIDATOR_ENTITY_BLOCK_CONTENT_DEFAULTS: Val = Map(&[
    ("bundles", List(&[])),
    ("access", Bool(false)),
    ("operation", Str("view")),
    ("multiple", Bool(false)),
]);

const PLUGINS_ARGUMENT_VALIDATOR_ENTITY_BLOCK_CONTENT_FORM: Val = Map(&[
    (
        "bundles",
        Map(&[
            ("#title", Str("Block type")),
            ("#default_value", List(&[])),
            ("#type", Str("checkboxes")),
            ("#options", Map(&[("basic", Str("Basic block"))])),
            (
                "#description",
                Map(&[("$t", Str("If none are selected, all are allowed."))]),
            ),
        ]),
    ),
    (
        "access",
        Map(&[
            ("#type", Str("checkbox")),
            (
                "#title",
                Map(&[
                    ("$t", Str("Validate user has access to the %name")),
                    (
                        "$args",
                        Map(&[("%name", Map(&[("$t", Str("Content block"))]))]),
                    ),
                ]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.access"))])),
        ]),
    ),
    (
        "operation",
        Map(&[
            ("#type", Str("radios")),
            ("#title", Map(&[("$t", Str("Access operation to check"))])),
            (
                "#options",
                Map(&[
                    ("view", Map(&[("$t", Str("View"))])),
                    ("update", Map(&[("$t", Str("Edit"))])),
                    ("delete", Map(&[("$t", Str("Delete"))])),
                ]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.operation"))])),
            (
                "#states",
                Map(&[(
                    "visible",
                    Map(&[(
                        ":input[name=\"options[validate][options][entity---block_content][access]\"]",
                        Map(&[("checked", Bool(true))]),
                    )]),
                )]),
            ),
        ]),
    ),
    (
        "multiple",
        Map(&[
            ("#type", Str("radios")),
            ("#title", Map(&[("$t", Str("Multiple arguments"))])),
            (
                "#options",
                List(&[
                    Map(&[
                        ("$t", Str("Single ID")),
                        (
                            "$args",
                            Map(&[("%type", Map(&[("$t", Str("Content block"))]))]),
                        ),
                    ]),
                    Map(&[
                        ("$t", Str("One or more IDs separated by , or +")),
                        (
                            "$args",
                            Map(&[("%type", Map(&[("$t", Str("Content block"))]))]),
                        ),
                    ]),
                ]),
            ),
            ("#default_value", Map(&[("$str", Str("opt.multiple"))])),
        ]),
    ),
]);

const PLUGINS_ARGUMENT_VALIDATOR_ENTITY_BLOCK_CONTENT_TYPE_DEFAULTS: Val = Map(&[
    ("bundles", List(&[])),
    ("access", Bool(false)),
    ("operation", Str("view")),
    ("multiple", Bool(false)),
]);

const PLUGINS_ARGUMENT_VALIDATOR_ENTITY_BLOCK_CONTENT_TYPE_FORM: Val = Map(&[
    (
        "access",
        Map(&[
            ("#type", Str("checkbox")),
            (
                "#title",
                Map(&[
                    ("$t", Str("Validate user has access to the %name")),
                    (
                        "$args",
                        Map(&[("%name", Map(&[("$t", Str("Block type"))]))]),
                    ),
                ]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.access"))])),
        ]),
    ),
    (
        "operation",
        Map(&[
            ("#type", Str("radios")),
            ("#title", Map(&[("$t", Str("Access operation to check"))])),
            (
                "#options",
                Map(&[
                    ("view", Map(&[("$t", Str("View"))])),
                    ("update", Map(&[("$t", Str("Edit"))])),
                    ("delete", Map(&[("$t", Str("Delete"))])),
                ]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.operation"))])),
            (
                "#states",
                Map(&[(
                    "visible",
                    Map(&[(
                        ":input[name=\"options[validate][options][entity---block_content_type][access]\"]",
                        Map(&[("checked", Bool(true))]),
                    )]),
                )]),
            ),
        ]),
    ),
    (
        "multiple",
        Map(&[
            ("#type", Str("radios")),
            ("#title", Map(&[("$t", Str("Multiple arguments"))])),
            (
                "#options",
                List(&[
                    Map(&[
                        ("$t", Str("Single ID")),
                        (
                            "$args",
                            Map(&[("%type", Map(&[("$t", Str("Block type"))]))]),
                        ),
                    ]),
                    Map(&[
                        ("$t", Str("One or more IDs separated by , or +")),
                        (
                            "$args",
                            Map(&[("%type", Map(&[("$t", Str("Block type"))]))]),
                        ),
                    ]),
                ]),
            ),
            ("#default_value", Map(&[("$str", Str("opt.multiple"))])),
        ]),
    ),
]);

const PLUGINS_ARGUMENT_VALIDATOR_ENTITY_EDITOR_DEFAULTS: Val = Map(&[
    ("bundles", List(&[])),
    ("access", Bool(false)),
    ("operation", Str("view")),
    ("multiple", Bool(false)),
]);

const PLUGINS_ARGUMENT_VALIDATOR_ENTITY_EDITOR_FORM: Val = Map(&[
    (
        "access",
        Map(&[
            ("#type", Str("checkbox")),
            (
                "#title",
                Map(&[
                    ("$t", Str("Validate user has access to the %name")),
                    (
                        "$args",
                        Map(&[("%name", Map(&[("$t", Str("Text editor"))]))]),
                    ),
                ]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.access"))])),
        ]),
    ),
    (
        "operation",
        Map(&[
            ("#type", Str("radios")),
            ("#title", Map(&[("$t", Str("Access operation to check"))])),
            (
                "#options",
                Map(&[
                    ("view", Map(&[("$t", Str("View"))])),
                    ("update", Map(&[("$t", Str("Edit"))])),
                    ("delete", Map(&[("$t", Str("Delete"))])),
                ]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.operation"))])),
            (
                "#states",
                Map(&[(
                    "visible",
                    Map(&[(
                        ":input[name=\"options[validate][options][entity---editor][access]\"]",
                        Map(&[("checked", Bool(true))]),
                    )]),
                )]),
            ),
        ]),
    ),
    (
        "multiple",
        Map(&[
            ("#type", Str("radios")),
            ("#title", Map(&[("$t", Str("Multiple arguments"))])),
            (
                "#options",
                List(&[
                    Map(&[
                        ("$t", Str("Single ID")),
                        (
                            "$args",
                            Map(&[("%type", Map(&[("$t", Str("Text editor"))]))]),
                        ),
                    ]),
                    Map(&[
                        ("$t", Str("One or more IDs separated by , or +")),
                        (
                            "$args",
                            Map(&[("%type", Map(&[("$t", Str("Text editor"))]))]),
                        ),
                    ]),
                ]),
            ),
            ("#default_value", Map(&[("$str", Str("opt.multiple"))])),
        ]),
    ),
]);

const PLUGINS_ARGUMENT_VALIDATOR_ENTITY_FIELD_STORAGE_CONFIG_DEFAULTS: Val = Map(&[
    ("bundles", List(&[])),
    ("access", Bool(false)),
    ("operation", Str("view")),
    ("multiple", Bool(false)),
]);

const PLUGINS_ARGUMENT_VALIDATOR_ENTITY_FIELD_STORAGE_CONFIG_FORM: Val = Map(&[
    (
        "access",
        Map(&[
            ("#type", Str("checkbox")),
            (
                "#title",
                Map(&[
                    ("$t", Str("Validate user has access to the %name")),
                    (
                        "$args",
                        Map(&[("%name", Map(&[("$t", Str("Field storage"))]))]),
                    ),
                ]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.access"))])),
        ]),
    ),
    (
        "operation",
        Map(&[
            ("#type", Str("radios")),
            ("#title", Map(&[("$t", Str("Access operation to check"))])),
            (
                "#options",
                Map(&[
                    ("view", Map(&[("$t", Str("View"))])),
                    ("update", Map(&[("$t", Str("Edit"))])),
                    ("delete", Map(&[("$t", Str("Delete"))])),
                ]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.operation"))])),
            (
                "#states",
                Map(&[(
                    "visible",
                    Map(&[(
                        ":input[name=\"options[validate][options][entity---field_storage_config][access]\"]",
                        Map(&[("checked", Bool(true))]),
                    )]),
                )]),
            ),
        ]),
    ),
    (
        "multiple",
        Map(&[
            ("#type", Str("radios")),
            ("#title", Map(&[("$t", Str("Multiple arguments"))])),
            (
                "#options",
                List(&[
                    Map(&[
                        ("$t", Str("Single ID")),
                        (
                            "$args",
                            Map(&[("%type", Map(&[("$t", Str("Field storage"))]))]),
                        ),
                    ]),
                    Map(&[
                        ("$t", Str("One or more IDs separated by , or +")),
                        (
                            "$args",
                            Map(&[("%type", Map(&[("$t", Str("Field storage"))]))]),
                        ),
                    ]),
                ]),
            ),
            ("#default_value", Map(&[("$str", Str("opt.multiple"))])),
        ]),
    ),
]);

const PLUGINS_ARGUMENT_VALIDATOR_ENTITY_FIELD_CONFIG_DEFAULTS: Val = Map(&[
    ("bundles", List(&[])),
    ("access", Bool(false)),
    ("operation", Str("view")),
    ("multiple", Bool(false)),
]);

const PLUGINS_ARGUMENT_VALIDATOR_ENTITY_FIELD_CONFIG_FORM: Val = Map(&[
    (
        "access",
        Map(&[
            ("#type", Str("checkbox")),
            (
                "#title",
                Map(&[
                    ("$t", Str("Validate user has access to the %name")),
                    ("$args", Map(&[("%name", Map(&[("$t", Str("Field"))]))])),
                ]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.access"))])),
        ]),
    ),
    (
        "operation",
        Map(&[
            ("#type", Str("radios")),
            ("#title", Map(&[("$t", Str("Access operation to check"))])),
            (
                "#options",
                Map(&[
                    ("view", Map(&[("$t", Str("View"))])),
                    ("update", Map(&[("$t", Str("Edit"))])),
                    ("delete", Map(&[("$t", Str("Delete"))])),
                ]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.operation"))])),
            (
                "#states",
                Map(&[(
                    "visible",
                    Map(&[(
                        ":input[name=\"options[validate][options][entity---field_config][access]\"]",
                        Map(&[("checked", Bool(true))]),
                    )]),
                )]),
            ),
        ]),
    ),
    (
        "multiple",
        Map(&[
            ("#type", Str("radios")),
            ("#title", Map(&[("$t", Str("Multiple arguments"))])),
            (
                "#options",
                List(&[
                    Map(&[
                        ("$t", Str("Single ID")),
                        ("$args", Map(&[("%type", Map(&[("$t", Str("Field"))]))])),
                    ]),
                    Map(&[
                        ("$t", Str("One or more IDs separated by , or +")),
                        ("$args", Map(&[("%type", Map(&[("$t", Str("Field"))]))])),
                    ]),
                ]),
            ),
            ("#default_value", Map(&[("$str", Str("opt.multiple"))])),
        ]),
    ),
]);

const PLUGINS_ARGUMENT_VALIDATOR_ENTITY_FILE_DEFAULTS: Val = Map(&[
    ("bundles", List(&[])),
    ("access", Bool(false)),
    ("operation", Str("view")),
    ("multiple", Bool(false)),
]);

const PLUGINS_ARGUMENT_VALIDATOR_ENTITY_FILE_FORM: Val = Map(&[
    (
        "access",
        Map(&[
            ("#type", Str("checkbox")),
            (
                "#title",
                Map(&[
                    ("$t", Str("Validate user has access to the %name")),
                    ("$args", Map(&[("%name", Map(&[("$t", Str("File"))]))])),
                ]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.access"))])),
        ]),
    ),
    (
        "operation",
        Map(&[
            ("#type", Str("radios")),
            ("#title", Map(&[("$t", Str("Access operation to check"))])),
            (
                "#options",
                Map(&[
                    ("view", Map(&[("$t", Str("View"))])),
                    ("update", Map(&[("$t", Str("Edit"))])),
                    ("delete", Map(&[("$t", Str("Delete"))])),
                ]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.operation"))])),
            (
                "#states",
                Map(&[(
                    "visible",
                    Map(&[(
                        ":input[name=\"options[validate][options][entity---file][access]\"]",
                        Map(&[("checked", Bool(true))]),
                    )]),
                )]),
            ),
        ]),
    ),
    (
        "multiple",
        Map(&[
            ("#type", Str("radios")),
            ("#title", Map(&[("$t", Str("Multiple arguments"))])),
            (
                "#options",
                List(&[
                    Map(&[
                        ("$t", Str("Single ID")),
                        ("$args", Map(&[("%type", Map(&[("$t", Str("File"))]))])),
                    ]),
                    Map(&[
                        ("$t", Str("One or more IDs separated by , or +")),
                        ("$args", Map(&[("%type", Map(&[("$t", Str("File"))]))])),
                    ]),
                ]),
            ),
            ("#default_value", Map(&[("$str", Str("opt.multiple"))])),
        ]),
    ),
]);

const PLUGINS_ARGUMENT_VALIDATOR_ENTITY_FILTER_FORMAT_DEFAULTS: Val = Map(&[
    ("bundles", List(&[])),
    ("access", Bool(false)),
    ("operation", Str("view")),
    ("multiple", Bool(false)),
]);

const PLUGINS_ARGUMENT_VALIDATOR_ENTITY_FILTER_FORMAT_FORM: Val = Map(&[
    (
        "access",
        Map(&[
            ("#type", Str("checkbox")),
            (
                "#title",
                Map(&[
                    ("$t", Str("Validate user has access to the %name")),
                    (
                        "$args",
                        Map(&[("%name", Map(&[("$t", Str("Text format"))]))]),
                    ),
                ]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.access"))])),
        ]),
    ),
    (
        "operation",
        Map(&[
            ("#type", Str("radios")),
            ("#title", Map(&[("$t", Str("Access operation to check"))])),
            (
                "#options",
                Map(&[
                    ("view", Map(&[("$t", Str("View"))])),
                    ("update", Map(&[("$t", Str("Edit"))])),
                    ("delete", Map(&[("$t", Str("Delete"))])),
                ]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.operation"))])),
            (
                "#states",
                Map(&[(
                    "visible",
                    Map(&[(
                        ":input[name=\"options[validate][options][entity---filter_format][access]\"]",
                        Map(&[("checked", Bool(true))]),
                    )]),
                )]),
            ),
        ]),
    ),
    (
        "multiple",
        Map(&[
            ("#type", Str("radios")),
            ("#title", Map(&[("$t", Str("Multiple arguments"))])),
            (
                "#options",
                List(&[
                    Map(&[
                        ("$t", Str("Single ID")),
                        (
                            "$args",
                            Map(&[("%type", Map(&[("$t", Str("Text format"))]))]),
                        ),
                    ]),
                    Map(&[
                        ("$t", Str("One or more IDs separated by , or +")),
                        (
                            "$args",
                            Map(&[("%type", Map(&[("$t", Str("Text format"))]))]),
                        ),
                    ]),
                ]),
            ),
            ("#default_value", Map(&[("$str", Str("opt.multiple"))])),
        ]),
    ),
]);

const PLUGINS_ARGUMENT_VALIDATOR_ENTITY_IMAGE_STYLE_DEFAULTS: Val = Map(&[
    ("bundles", List(&[])),
    ("access", Bool(false)),
    ("operation", Str("view")),
    ("multiple", Bool(false)),
]);

const PLUGINS_ARGUMENT_VALIDATOR_ENTITY_IMAGE_STYLE_FORM: Val = Map(&[
    (
        "access",
        Map(&[
            ("#type", Str("checkbox")),
            (
                "#title",
                Map(&[
                    ("$t", Str("Validate user has access to the %name")),
                    (
                        "$args",
                        Map(&[("%name", Map(&[("$t", Str("Image style"))]))]),
                    ),
                ]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.access"))])),
        ]),
    ),
    (
        "operation",
        Map(&[
            ("#type", Str("radios")),
            ("#title", Map(&[("$t", Str("Access operation to check"))])),
            (
                "#options",
                Map(&[
                    ("view", Map(&[("$t", Str("View"))])),
                    ("update", Map(&[("$t", Str("Edit"))])),
                    ("delete", Map(&[("$t", Str("Delete"))])),
                ]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.operation"))])),
            (
                "#states",
                Map(&[(
                    "visible",
                    Map(&[(
                        ":input[name=\"options[validate][options][entity---image_style][access]\"]",
                        Map(&[("checked", Bool(true))]),
                    )]),
                )]),
            ),
        ]),
    ),
    (
        "multiple",
        Map(&[
            ("#type", Str("radios")),
            ("#title", Map(&[("$t", Str("Multiple arguments"))])),
            (
                "#options",
                List(&[
                    Map(&[
                        ("$t", Str("Single ID")),
                        (
                            "$args",
                            Map(&[("%type", Map(&[("$t", Str("Image style"))]))]),
                        ),
                    ]),
                    Map(&[
                        ("$t", Str("One or more IDs separated by , or +")),
                        (
                            "$args",
                            Map(&[("%type", Map(&[("$t", Str("Image style"))]))]),
                        ),
                    ]),
                ]),
            ),
            ("#default_value", Map(&[("$str", Str("opt.multiple"))])),
        ]),
    ),
]);

const PLUGINS_ARGUMENT_VALIDATOR_ENTITY_MENU_LINK_CONTENT_DEFAULTS: Val = Map(&[
    ("bundles", List(&[])),
    ("access", Bool(false)),
    ("operation", Str("view")),
    ("multiple", Bool(false)),
]);

const PLUGINS_ARGUMENT_VALIDATOR_ENTITY_MENU_LINK_CONTENT_FORM: Val = Map(&[
    (
        "bundles",
        Map(&[
            ("#title", Str("Custom menu link bundle")),
            ("#default_value", List(&[])),
            ("#type", Str("checkboxes")),
            (
                "#options",
                Map(&[("menu_link_content", Map(&[("$t", Str("Custom menu link"))]))]),
            ),
            (
                "#description",
                Map(&[("$t", Str("If none are selected, all are allowed."))]),
            ),
        ]),
    ),
    (
        "access",
        Map(&[
            ("#type", Str("checkbox")),
            (
                "#title",
                Map(&[
                    ("$t", Str("Validate user has access to the %name")),
                    (
                        "$args",
                        Map(&[("%name", Map(&[("$t", Str("Custom menu link"))]))]),
                    ),
                ]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.access"))])),
        ]),
    ),
    (
        "operation",
        Map(&[
            ("#type", Str("radios")),
            ("#title", Map(&[("$t", Str("Access operation to check"))])),
            (
                "#options",
                Map(&[
                    ("view", Map(&[("$t", Str("View"))])),
                    ("update", Map(&[("$t", Str("Edit"))])),
                    ("delete", Map(&[("$t", Str("Delete"))])),
                ]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.operation"))])),
            (
                "#states",
                Map(&[(
                    "visible",
                    Map(&[(
                        ":input[name=\"options[validate][options][entity---menu_link_content][access]\"]",
                        Map(&[("checked", Bool(true))]),
                    )]),
                )]),
            ),
        ]),
    ),
    (
        "multiple",
        Map(&[
            ("#type", Str("radios")),
            ("#title", Map(&[("$t", Str("Multiple arguments"))])),
            (
                "#options",
                List(&[
                    Map(&[
                        ("$t", Str("Single ID")),
                        (
                            "$args",
                            Map(&[("%type", Map(&[("$t", Str("Custom menu link"))]))]),
                        ),
                    ]),
                    Map(&[
                        ("$t", Str("One or more IDs separated by , or +")),
                        (
                            "$args",
                            Map(&[("%type", Map(&[("$t", Str("Custom menu link"))]))]),
                        ),
                    ]),
                ]),
            ),
            ("#default_value", Map(&[("$str", Str("opt.multiple"))])),
        ]),
    ),
]);

const PLUGINS_ARGUMENT_VALIDATOR_ENTITY_NODE_DEFAULTS: Val = Map(&[
    ("bundles", List(&[])),
    ("access", Bool(false)),
    ("operation", Str("view")),
    ("multiple", Bool(false)),
]);

const PLUGINS_ARGUMENT_VALIDATOR_ENTITY_NODE_FORM: Val = Map(&[
    (
        "bundles",
        Map(&[
            ("#title", Str("Content type")),
            ("#default_value", List(&[])),
            ("#type", Str("checkboxes")),
            ("#options", Map(&[("article", Str("Article"))])),
            (
                "#description",
                Map(&[("$t", Str("If none are selected, all are allowed."))]),
            ),
        ]),
    ),
    (
        "access",
        Map(&[
            ("#type", Str("checkbox")),
            (
                "#title",
                Map(&[
                    ("$t", Str("Validate user has access to the %name")),
                    ("$args", Map(&[("%name", Map(&[("$t", Str("Content"))]))])),
                ]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.access"))])),
        ]),
    ),
    (
        "operation",
        Map(&[
            ("#type", Str("radios")),
            ("#title", Map(&[("$t", Str("Access operation to check"))])),
            (
                "#options",
                Map(&[
                    ("view", Map(&[("$t", Str("View"))])),
                    ("update", Map(&[("$t", Str("Edit"))])),
                    ("delete", Map(&[("$t", Str("Delete"))])),
                ]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.operation"))])),
            (
                "#states",
                Map(&[(
                    "visible",
                    Map(&[(
                        ":input[name=\"options[validate][options][entity---node][access]\"]",
                        Map(&[("checked", Bool(true))]),
                    )]),
                )]),
            ),
        ]),
    ),
    (
        "multiple",
        Map(&[
            ("#type", Str("radios")),
            ("#title", Map(&[("$t", Str("Multiple arguments"))])),
            (
                "#options",
                List(&[
                    Map(&[
                        ("$t", Str("Single ID")),
                        ("$args", Map(&[("%type", Map(&[("$t", Str("Content"))]))])),
                    ]),
                    Map(&[
                        ("$t", Str("One or more IDs separated by , or +")),
                        ("$args", Map(&[("%type", Map(&[("$t", Str("Content"))]))])),
                    ]),
                ]),
            ),
            ("#default_value", Map(&[("$str", Str("opt.multiple"))])),
        ]),
    ),
]);

const PLUGINS_ARGUMENT_VALIDATOR_ENTITY_NODE_TYPE_DEFAULTS: Val = Map(&[
    ("bundles", List(&[])),
    ("access", Bool(false)),
    ("operation", Str("view")),
    ("multiple", Bool(false)),
]);

const PLUGINS_ARGUMENT_VALIDATOR_ENTITY_NODE_TYPE_FORM: Val = Map(&[
    (
        "access",
        Map(&[
            ("#type", Str("checkbox")),
            (
                "#title",
                Map(&[
                    ("$t", Str("Validate user has access to the %name")),
                    (
                        "$args",
                        Map(&[("%name", Map(&[("$t", Str("Content type"))]))]),
                    ),
                ]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.access"))])),
        ]),
    ),
    (
        "operation",
        Map(&[
            ("#type", Str("radios")),
            ("#title", Map(&[("$t", Str("Access operation to check"))])),
            (
                "#options",
                Map(&[
                    ("view", Map(&[("$t", Str("View"))])),
                    ("update", Map(&[("$t", Str("Edit"))])),
                    ("delete", Map(&[("$t", Str("Delete"))])),
                ]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.operation"))])),
            (
                "#states",
                Map(&[(
                    "visible",
                    Map(&[(
                        ":input[name=\"options[validate][options][entity---node_type][access]\"]",
                        Map(&[("checked", Bool(true))]),
                    )]),
                )]),
            ),
        ]),
    ),
    (
        "multiple",
        Map(&[
            ("#type", Str("radios")),
            ("#title", Map(&[("$t", Str("Multiple arguments"))])),
            (
                "#options",
                List(&[
                    Map(&[
                        ("$t", Str("Single ID")),
                        (
                            "$args",
                            Map(&[("%type", Map(&[("$t", Str("Content type"))]))]),
                        ),
                    ]),
                    Map(&[
                        ("$t", Str("One or more IDs separated by , or +")),
                        (
                            "$args",
                            Map(&[("%type", Map(&[("$t", Str("Content type"))]))]),
                        ),
                    ]),
                ]),
            ),
            ("#default_value", Map(&[("$str", Str("opt.multiple"))])),
        ]),
    ),
]);

const PLUGINS_ARGUMENT_VALIDATOR_ENTITY_PATH_ALIAS_DEFAULTS: Val = Map(&[
    ("bundles", List(&[])),
    ("access", Bool(false)),
    ("operation", Str("view")),
    ("multiple", Bool(false)),
]);

const PLUGINS_ARGUMENT_VALIDATOR_ENTITY_PATH_ALIAS_FORM: Val = Map(&[
    (
        "access",
        Map(&[
            ("#type", Str("checkbox")),
            (
                "#title",
                Map(&[
                    ("$t", Str("Validate user has access to the %name")),
                    ("$args", Map(&[("%name", Map(&[("$t", Str("URL alias"))]))])),
                ]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.access"))])),
        ]),
    ),
    (
        "operation",
        Map(&[
            ("#type", Str("radios")),
            ("#title", Map(&[("$t", Str("Access operation to check"))])),
            (
                "#options",
                Map(&[
                    ("view", Map(&[("$t", Str("View"))])),
                    ("update", Map(&[("$t", Str("Edit"))])),
                    ("delete", Map(&[("$t", Str("Delete"))])),
                ]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.operation"))])),
            (
                "#states",
                Map(&[(
                    "visible",
                    Map(&[(
                        ":input[name=\"options[validate][options][entity---path_alias][access]\"]",
                        Map(&[("checked", Bool(true))]),
                    )]),
                )]),
            ),
        ]),
    ),
    (
        "multiple",
        Map(&[
            ("#type", Str("radios")),
            ("#title", Map(&[("$t", Str("Multiple arguments"))])),
            (
                "#options",
                List(&[
                    Map(&[
                        ("$t", Str("Single ID")),
                        ("$args", Map(&[("%type", Map(&[("$t", Str("URL alias"))]))])),
                    ]),
                    Map(&[
                        ("$t", Str("One or more IDs separated by , or +")),
                        ("$args", Map(&[("%type", Map(&[("$t", Str("URL alias"))]))])),
                    ]),
                ]),
            ),
            ("#default_value", Map(&[("$str", Str("opt.multiple"))])),
        ]),
    ),
]);

const PLUGINS_ARGUMENT_VALIDATOR_ENTITY_ACTION_DEFAULTS: Val = Map(&[
    ("bundles", List(&[])),
    ("access", Bool(false)),
    ("operation", Str("view")),
    ("multiple", Bool(false)),
]);

const PLUGINS_ARGUMENT_VALIDATOR_ENTITY_ACTION_FORM: Val = Map(&[
    (
        "access",
        Map(&[
            ("#type", Str("checkbox")),
            (
                "#title",
                Map(&[
                    ("$t", Str("Validate user has access to the %name")),
                    ("$args", Map(&[("%name", Map(&[("$t", Str("Action"))]))])),
                ]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.access"))])),
        ]),
    ),
    (
        "operation",
        Map(&[
            ("#type", Str("radios")),
            ("#title", Map(&[("$t", Str("Access operation to check"))])),
            (
                "#options",
                Map(&[
                    ("view", Map(&[("$t", Str("View"))])),
                    ("update", Map(&[("$t", Str("Edit"))])),
                    ("delete", Map(&[("$t", Str("Delete"))])),
                ]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.operation"))])),
            (
                "#states",
                Map(&[(
                    "visible",
                    Map(&[(
                        ":input[name=\"options[validate][options][entity---action][access]\"]",
                        Map(&[("checked", Bool(true))]),
                    )]),
                )]),
            ),
        ]),
    ),
    (
        "multiple",
        Map(&[
            ("#type", Str("radios")),
            ("#title", Map(&[("$t", Str("Multiple arguments"))])),
            (
                "#options",
                List(&[
                    Map(&[
                        ("$t", Str("Single ID")),
                        ("$args", Map(&[("%type", Map(&[("$t", Str("Action"))]))])),
                    ]),
                    Map(&[
                        ("$t", Str("One or more IDs separated by , or +")),
                        ("$args", Map(&[("%type", Map(&[("$t", Str("Action"))]))])),
                    ]),
                ]),
            ),
            ("#default_value", Map(&[("$str", Str("opt.multiple"))])),
        ]),
    ),
]);

const PLUGINS_ARGUMENT_VALIDATOR_ENTITY_MENU_DEFAULTS: Val = Map(&[
    ("bundles", List(&[])),
    ("access", Bool(false)),
    ("operation", Str("view")),
    ("multiple", Bool(false)),
]);

const PLUGINS_ARGUMENT_VALIDATOR_ENTITY_MENU_FORM: Val = Map(&[
    (
        "access",
        Map(&[
            ("#type", Str("checkbox")),
            (
                "#title",
                Map(&[
                    ("$t", Str("Validate user has access to the %name")),
                    ("$args", Map(&[("%name", Map(&[("$t", Str("Menu"))]))])),
                ]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.access"))])),
        ]),
    ),
    (
        "operation",
        Map(&[
            ("#type", Str("radios")),
            ("#title", Map(&[("$t", Str("Access operation to check"))])),
            (
                "#options",
                Map(&[
                    ("view", Map(&[("$t", Str("View"))])),
                    ("update", Map(&[("$t", Str("Edit"))])),
                    ("delete", Map(&[("$t", Str("Delete"))])),
                ]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.operation"))])),
            (
                "#states",
                Map(&[(
                    "visible",
                    Map(&[(
                        ":input[name=\"options[validate][options][entity---menu][access]\"]",
                        Map(&[("checked", Bool(true))]),
                    )]),
                )]),
            ),
        ]),
    ),
    (
        "multiple",
        Map(&[
            ("#type", Str("radios")),
            ("#title", Map(&[("$t", Str("Multiple arguments"))])),
            (
                "#options",
                List(&[
                    Map(&[
                        ("$t", Str("Single ID")),
                        ("$args", Map(&[("%type", Map(&[("$t", Str("Menu"))]))])),
                    ]),
                    Map(&[
                        ("$t", Str("One or more IDs separated by , or +")),
                        ("$args", Map(&[("%type", Map(&[("$t", Str("Menu"))]))])),
                    ]),
                ]),
            ),
            ("#default_value", Map(&[("$str", Str("opt.multiple"))])),
        ]),
    ),
]);

const PLUGINS_ARGUMENT_VALIDATOR_ENTITY_TAXONOMY_VOCABULARY_DEFAULTS: Val = Map(&[
    ("bundles", List(&[])),
    ("access", Bool(false)),
    ("operation", Str("view")),
    ("multiple", Bool(false)),
]);

const PLUGINS_ARGUMENT_VALIDATOR_ENTITY_TAXONOMY_VOCABULARY_FORM: Val = Map(&[
    (
        "access",
        Map(&[
            ("#type", Str("checkbox")),
            (
                "#title",
                Map(&[
                    ("$t", Str("Validate user has access to the %name")),
                    (
                        "$args",
                        Map(&[("%name", Map(&[("$t", Str("Taxonomy vocabulary"))]))]),
                    ),
                ]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.access"))])),
        ]),
    ),
    (
        "operation",
        Map(&[
            ("#type", Str("radios")),
            ("#title", Map(&[("$t", Str("Access operation to check"))])),
            (
                "#options",
                Map(&[
                    ("view", Map(&[("$t", Str("View"))])),
                    ("update", Map(&[("$t", Str("Edit"))])),
                    ("delete", Map(&[("$t", Str("Delete"))])),
                ]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.operation"))])),
            (
                "#states",
                Map(&[(
                    "visible",
                    Map(&[(
                        ":input[name=\"options[validate][options][entity---taxonomy_vocabulary][access]\"]",
                        Map(&[("checked", Bool(true))]),
                    )]),
                )]),
            ),
        ]),
    ),
    (
        "multiple",
        Map(&[
            ("#type", Str("radios")),
            ("#title", Map(&[("$t", Str("Multiple arguments"))])),
            (
                "#options",
                List(&[
                    Map(&[
                        ("$t", Str("Single ID")),
                        (
                            "$args",
                            Map(&[("%type", Map(&[("$t", Str("Taxonomy vocabulary"))]))]),
                        ),
                    ]),
                    Map(&[
                        ("$t", Str("One or more IDs separated by , or +")),
                        (
                            "$args",
                            Map(&[("%type", Map(&[("$t", Str("Taxonomy vocabulary"))]))]),
                        ),
                    ]),
                ]),
            ),
            ("#default_value", Map(&[("$str", Str("opt.multiple"))])),
        ]),
    ),
]);

const PLUGINS_ARGUMENT_VALIDATOR_ENTITY_TAXONOMY_TERM_DEFAULTS: Val = Map(&[
    ("bundles", List(&[])),
    ("access", Bool(false)),
    ("operation", Str("view")),
    ("multiple", Bool(false)),
]);

const PLUGINS_ARGUMENT_VALIDATOR_ENTITY_TAXONOMY_TERM_FORM: Val = Map(&[
    (
        "bundles",
        Map(&[
            ("#title", Str("Vocabulary")),
            ("#default_value", List(&[])),
            ("#type", Str("checkboxes")),
            ("#options", List(&[])),
            (
                "#description",
                Map(&[("$t", Str("If none are selected, all are allowed."))]),
            ),
        ]),
    ),
    (
        "access",
        Map(&[
            ("#type", Str("checkbox")),
            (
                "#title",
                Map(&[
                    ("$t", Str("Validate user has access to the %name")),
                    (
                        "$args",
                        Map(&[("%name", Map(&[("$t", Str("Taxonomy term"))]))]),
                    ),
                ]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.access"))])),
        ]),
    ),
    (
        "operation",
        Map(&[
            ("#type", Str("radios")),
            ("#title", Map(&[("$t", Str("Access operation to check"))])),
            (
                "#options",
                Map(&[
                    ("view", Map(&[("$t", Str("View"))])),
                    ("update", Map(&[("$t", Str("Edit"))])),
                    ("delete", Map(&[("$t", Str("Delete"))])),
                ]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.operation"))])),
            (
                "#states",
                Map(&[(
                    "visible",
                    Map(&[(
                        ":input[name=\"options[validate][options][entity---taxonomy_term][access]\"]",
                        Map(&[("checked", Bool(true))]),
                    )]),
                )]),
            ),
        ]),
    ),
    (
        "multiple",
        Map(&[
            ("#type", Str("radios")),
            ("#title", Map(&[("$t", Str("Multiple arguments"))])),
            (
                "#options",
                List(&[
                    Map(&[
                        ("$t", Str("Single ID")),
                        (
                            "$args",
                            Map(&[("%type", Map(&[("$t", Str("Taxonomy term"))]))]),
                        ),
                    ]),
                    Map(&[
                        ("$t", Str("One or more IDs separated by , or +")),
                        (
                            "$args",
                            Map(&[("%type", Map(&[("$t", Str("Taxonomy term"))]))]),
                        ),
                    ]),
                ]),
            ),
            ("#default_value", Map(&[("$str", Str("opt.multiple"))])),
        ]),
    ),
]);

const PLUGINS_ARGUMENT_VALIDATOR_ENTITY_USER_ROLE_DEFAULTS: Val = Map(&[
    ("bundles", List(&[])),
    ("access", Bool(false)),
    ("operation", Str("view")),
    ("multiple", Bool(false)),
]);

const PLUGINS_ARGUMENT_VALIDATOR_ENTITY_USER_ROLE_FORM: Val = Map(&[
    (
        "access",
        Map(&[
            ("#type", Str("checkbox")),
            (
                "#title",
                Map(&[
                    ("$t", Str("Validate user has access to the %name")),
                    ("$args", Map(&[("%name", Map(&[("$t", Str("Role"))]))])),
                ]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.access"))])),
        ]),
    ),
    (
        "operation",
        Map(&[
            ("#type", Str("radios")),
            ("#title", Map(&[("$t", Str("Access operation to check"))])),
            (
                "#options",
                Map(&[
                    ("view", Map(&[("$t", Str("View"))])),
                    ("update", Map(&[("$t", Str("Edit"))])),
                    ("delete", Map(&[("$t", Str("Delete"))])),
                ]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.operation"))])),
            (
                "#states",
                Map(&[(
                    "visible",
                    Map(&[(
                        ":input[name=\"options[validate][options][entity---user_role][access]\"]",
                        Map(&[("checked", Bool(true))]),
                    )]),
                )]),
            ),
        ]),
    ),
    (
        "multiple",
        Map(&[
            ("#type", Str("radios")),
            ("#title", Map(&[("$t", Str("Multiple arguments"))])),
            (
                "#options",
                List(&[
                    Map(&[
                        ("$t", Str("Single ID")),
                        ("$args", Map(&[("%type", Map(&[("$t", Str("Role"))]))])),
                    ]),
                    Map(&[
                        ("$t", Str("One or more IDs separated by , or +")),
                        ("$args", Map(&[("%type", Map(&[("$t", Str("Role"))]))])),
                    ]),
                ]),
            ),
            ("#default_value", Map(&[("$str", Str("opt.multiple"))])),
        ]),
    ),
]);

const PLUGINS_ARGUMENT_VALIDATOR_ENTITY_USER_DEFAULTS: Val = Map(&[
    ("bundles", List(&[])),
    ("access", Bool(false)),
    ("operation", Str("view")),
    ("multiple", Bool(false)),
    ("restrict_roles", Bool(false)),
    ("roles", List(&[])),
]);

const PLUGINS_ARGUMENT_VALIDATOR_ENTITY_USER_FORM: Val = Map(&[
    (
        "access",
        Map(&[
            ("#type", Str("checkbox")),
            (
                "#title",
                Map(&[
                    ("$t", Str("Validate user has access to the %name")),
                    ("$args", Map(&[("%name", Map(&[("$t", Str("User"))]))])),
                ]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.access"))])),
        ]),
    ),
    (
        "operation",
        Map(&[
            ("#type", Str("radios")),
            ("#title", Map(&[("$t", Str("Access operation to check"))])),
            (
                "#options",
                Map(&[
                    ("view", Map(&[("$t", Str("View"))])),
                    ("update", Map(&[("$t", Str("Edit"))])),
                    ("delete", Map(&[("$t", Str("Delete"))])),
                ]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.operation"))])),
            (
                "#states",
                Map(&[(
                    "visible",
                    Map(&[(
                        ":input[name=\"options[validate][options][entity---user][access]\"]",
                        Map(&[("checked", Bool(true))]),
                    )]),
                )]),
            ),
        ]),
    ),
    (
        "multiple",
        Map(&[
            ("#type", Str("radios")),
            ("#title", Map(&[("$t", Str("Multiple arguments"))])),
            (
                "#options",
                List(&[
                    Map(&[
                        ("$t", Str("Single ID")),
                        ("$args", Map(&[("%type", Map(&[("$t", Str("User"))]))])),
                    ]),
                    Map(&[
                        ("$t", Str("One or more IDs separated by , or +")),
                        ("$args", Map(&[("%type", Map(&[("$t", Str("User"))]))])),
                    ]),
                ]),
            ),
            ("#default_value", Map(&[("$str", Str("opt.multiple"))])),
        ]),
    ),
    (
        "restrict_roles",
        Map(&[
            ("#type", Str("checkbox")),
            ("#title", Map(&[("$t", Str("Restrict user based on role"))])),
            ("#default_value", Map(&[("$v", Str("opt.restrict_roles"))])),
        ]),
    ),
    (
        "roles",
        Map(&[
            ("#type", Str("checkboxes")),
            (
                "#title",
                Map(&[("$t", Str("Restrict to the selected roles"))]),
            ),
            (
                "#options",
                Map(&[
                    ("authenticated", Str("Authenticated user")),
                    ("content_editor", Str("Content editor")),
                    ("administrator", Str("Administrator")),
                ]),
            ),
            ("#default_value", List(&[])),
            (
                "#description",
                Map(&[(
                    "$t",
                    Str("If no roles are selected, users from any role will be allowed."),
                )]),
            ),
            (
                "#states",
                Map(&[(
                    "visible",
                    Map(&[(
                        ":input[name=\"options[validate][options][entity---user][restrict_roles]\"]",
                        Map(&[("checked", Bool(true))]),
                    )]),
                )]),
            ),
        ]),
    ),
]);

const PLUGINS_ARGUMENT_VALIDATOR_ENTITY_VIEW_DEFAULTS: Val = Map(&[
    ("bundles", List(&[])),
    ("access", Bool(false)),
    ("operation", Str("view")),
    ("multiple", Bool(false)),
]);

const PLUGINS_ARGUMENT_VALIDATOR_ENTITY_VIEW_FORM: Val = Map(&[
    (
        "access",
        Map(&[
            ("#type", Str("checkbox")),
            (
                "#title",
                Map(&[
                    ("$t", Str("Validate user has access to the %name")),
                    ("$args", Map(&[("%name", Map(&[("$t", Str("View"))]))])),
                ]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.access"))])),
        ]),
    ),
    (
        "operation",
        Map(&[
            ("#type", Str("radios")),
            ("#title", Map(&[("$t", Str("Access operation to check"))])),
            (
                "#options",
                Map(&[
                    ("view", Map(&[("$t", Str("View"))])),
                    ("update", Map(&[("$t", Str("Edit"))])),
                    ("delete", Map(&[("$t", Str("Delete"))])),
                ]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.operation"))])),
            (
                "#states",
                Map(&[(
                    "visible",
                    Map(&[(
                        ":input[name=\"options[validate][options][entity---view][access]\"]",
                        Map(&[("checked", Bool(true))]),
                    )]),
                )]),
            ),
        ]),
    ),
    (
        "multiple",
        Map(&[
            ("#type", Str("radios")),
            ("#title", Map(&[("$t", Str("Multiple arguments"))])),
            (
                "#options",
                List(&[
                    Map(&[
                        ("$t", Str("Single ID")),
                        ("$args", Map(&[("%type", Map(&[("$t", Str("View"))]))])),
                    ]),
                    Map(&[
                        ("$t", Str("One or more IDs separated by , or +")),
                        ("$args", Map(&[("%type", Map(&[("$t", Str("View"))]))])),
                    ]),
                ]),
            ),
            ("#default_value", Map(&[("$str", Str("opt.multiple"))])),
        ]),
    ),
]);

const PLUGINS_ARGUMENT_VALIDATOR_ENTITY_DESIGN_TOKEN_DEFAULTS: Val = Map(&[
    ("bundles", List(&[])),
    ("access", Bool(false)),
    ("operation", Str("view")),
    ("multiple", Bool(false)),
]);

const PLUGINS_ARGUMENT_VALIDATOR_ENTITY_DESIGN_TOKEN_FORM: Val = Map(&[
    (
        "access",
        Map(&[
            ("#type", Str("checkbox")),
            (
                "#title",
                Map(&[
                    ("$t", Str("Validate user has access to the %name")),
                    (
                        "$args",
                        Map(&[("%name", Map(&[("$t", Str("Design token"))]))]),
                    ),
                ]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.access"))])),
        ]),
    ),
    (
        "operation",
        Map(&[
            ("#type", Str("radios")),
            ("#title", Map(&[("$t", Str("Access operation to check"))])),
            (
                "#options",
                Map(&[
                    ("view", Map(&[("$t", Str("View"))])),
                    ("update", Map(&[("$t", Str("Edit"))])),
                    ("delete", Map(&[("$t", Str("Delete"))])),
                ]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.operation"))])),
            (
                "#states",
                Map(&[(
                    "visible",
                    Map(&[(
                        ":input[name=\"options[validate][options][entity---design_token][access]\"]",
                        Map(&[("checked", Bool(true))]),
                    )]),
                )]),
            ),
        ]),
    ),
    (
        "multiple",
        Map(&[
            ("#type", Str("radios")),
            ("#title", Map(&[("$t", Str("Multiple arguments"))])),
            (
                "#options",
                List(&[
                    Map(&[
                        ("$t", Str("Single ID")),
                        (
                            "$args",
                            Map(&[("%type", Map(&[("$t", Str("Design token"))]))]),
                        ),
                    ]),
                    Map(&[
                        ("$t", Str("One or more IDs separated by , or +")),
                        (
                            "$args",
                            Map(&[("%type", Map(&[("$t", Str("Design token"))]))]),
                        ),
                    ]),
                ]),
            ),
            ("#default_value", Map(&[("$str", Str("opt.multiple"))])),
        ]),
    ),
]);

const PLUGINS_ARGUMENT_VALIDATOR_ENTITY_BASE_FIELD_OVERRIDE_DEFAULTS: Val = Map(&[
    ("bundles", List(&[])),
    ("access", Bool(false)),
    ("operation", Str("view")),
    ("multiple", Bool(false)),
]);

const PLUGINS_ARGUMENT_VALIDATOR_ENTITY_BASE_FIELD_OVERRIDE_FORM: Val = Map(&[
    (
        "access",
        Map(&[
            ("#type", Str("checkbox")),
            (
                "#title",
                Map(&[
                    ("$t", Str("Validate user has access to the %name")),
                    (
                        "$args",
                        Map(&[("%name", Map(&[("$t", Str("Base field override"))]))]),
                    ),
                ]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.access"))])),
        ]),
    ),
    (
        "operation",
        Map(&[
            ("#type", Str("radios")),
            ("#title", Map(&[("$t", Str("Access operation to check"))])),
            (
                "#options",
                Map(&[
                    ("view", Map(&[("$t", Str("View"))])),
                    ("update", Map(&[("$t", Str("Edit"))])),
                    ("delete", Map(&[("$t", Str("Delete"))])),
                ]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.operation"))])),
            (
                "#states",
                Map(&[(
                    "visible",
                    Map(&[(
                        ":input[name=\"options[validate][options][entity---base_field_override][access]\"]",
                        Map(&[("checked", Bool(true))]),
                    )]),
                )]),
            ),
        ]),
    ),
    (
        "multiple",
        Map(&[
            ("#type", Str("radios")),
            ("#title", Map(&[("$t", Str("Multiple arguments"))])),
            (
                "#options",
                List(&[
                    Map(&[
                        ("$t", Str("Single ID")),
                        (
                            "$args",
                            Map(&[("%type", Map(&[("$t", Str("Base field override"))]))]),
                        ),
                    ]),
                    Map(&[
                        ("$t", Str("One or more IDs separated by , or +")),
                        (
                            "$args",
                            Map(&[("%type", Map(&[("$t", Str("Base field override"))]))]),
                        ),
                    ]),
                ]),
            ),
            ("#default_value", Map(&[("$str", Str("opt.multiple"))])),
        ]),
    ),
]);

const PLUGINS_ARGUMENT_VALIDATOR_ENTITY_ENTITY_VIEW_MODE_DEFAULTS: Val = Map(&[
    ("bundles", List(&[])),
    ("access", Bool(false)),
    ("operation", Str("view")),
    ("multiple", Bool(false)),
]);

const PLUGINS_ARGUMENT_VALIDATOR_ENTITY_ENTITY_VIEW_MODE_FORM: Val = Map(&[
    (
        "access",
        Map(&[
            ("#type", Str("checkbox")),
            (
                "#title",
                Map(&[
                    ("$t", Str("Validate user has access to the %name")),
                    ("$args", Map(&[("%name", Map(&[("$t", Str("View mode"))]))])),
                ]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.access"))])),
        ]),
    ),
    (
        "operation",
        Map(&[
            ("#type", Str("radios")),
            ("#title", Map(&[("$t", Str("Access operation to check"))])),
            (
                "#options",
                Map(&[
                    ("view", Map(&[("$t", Str("View"))])),
                    ("update", Map(&[("$t", Str("Edit"))])),
                    ("delete", Map(&[("$t", Str("Delete"))])),
                ]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.operation"))])),
            (
                "#states",
                Map(&[(
                    "visible",
                    Map(&[(
                        ":input[name=\"options[validate][options][entity---entity_view_mode][access]\"]",
                        Map(&[("checked", Bool(true))]),
                    )]),
                )]),
            ),
        ]),
    ),
    (
        "multiple",
        Map(&[
            ("#type", Str("radios")),
            ("#title", Map(&[("$t", Str("Multiple arguments"))])),
            (
                "#options",
                List(&[
                    Map(&[
                        ("$t", Str("Single ID")),
                        ("$args", Map(&[("%type", Map(&[("$t", Str("View mode"))]))])),
                    ]),
                    Map(&[
                        ("$t", Str("One or more IDs separated by , or +")),
                        ("$args", Map(&[("%type", Map(&[("$t", Str("View mode"))]))])),
                    ]),
                ]),
            ),
            ("#default_value", Map(&[("$str", Str("opt.multiple"))])),
        ]),
    ),
]);

const PLUGINS_ARGUMENT_VALIDATOR_ENTITY_ENTITY_FORM_DISPLAY_DEFAULTS: Val = Map(&[
    ("bundles", List(&[])),
    ("access", Bool(false)),
    ("operation", Str("view")),
    ("multiple", Bool(false)),
]);

const PLUGINS_ARGUMENT_VALIDATOR_ENTITY_ENTITY_FORM_DISPLAY_FORM: Val = Map(&[
    (
        "access",
        Map(&[
            ("#type", Str("checkbox")),
            (
                "#title",
                Map(&[
                    ("$t", Str("Validate user has access to the %name")),
                    (
                        "$args",
                        Map(&[("%name", Map(&[("$t", Str("Entity form display"))]))]),
                    ),
                ]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.access"))])),
        ]),
    ),
    (
        "operation",
        Map(&[
            ("#type", Str("radios")),
            ("#title", Map(&[("$t", Str("Access operation to check"))])),
            (
                "#options",
                Map(&[
                    ("view", Map(&[("$t", Str("View"))])),
                    ("update", Map(&[("$t", Str("Edit"))])),
                    ("delete", Map(&[("$t", Str("Delete"))])),
                ]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.operation"))])),
            (
                "#states",
                Map(&[(
                    "visible",
                    Map(&[(
                        ":input[name=\"options[validate][options][entity---entity_form_display][access]\"]",
                        Map(&[("checked", Bool(true))]),
                    )]),
                )]),
            ),
        ]),
    ),
    (
        "multiple",
        Map(&[
            ("#type", Str("radios")),
            ("#title", Map(&[("$t", Str("Multiple arguments"))])),
            (
                "#options",
                List(&[
                    Map(&[
                        ("$t", Str("Single ID")),
                        (
                            "$args",
                            Map(&[("%type", Map(&[("$t", Str("Entity form display"))]))]),
                        ),
                    ]),
                    Map(&[
                        ("$t", Str("One or more IDs separated by , or +")),
                        (
                            "$args",
                            Map(&[("%type", Map(&[("$t", Str("Entity form display"))]))]),
                        ),
                    ]),
                ]),
            ),
            ("#default_value", Map(&[("$str", Str("opt.multiple"))])),
        ]),
    ),
]);

const PLUGINS_ARGUMENT_VALIDATOR_ENTITY_ENTITY_VIEW_DISPLAY_DEFAULTS: Val = Map(&[
    ("bundles", List(&[])),
    ("access", Bool(false)),
    ("operation", Str("view")),
    ("multiple", Bool(false)),
]);

const PLUGINS_ARGUMENT_VALIDATOR_ENTITY_ENTITY_VIEW_DISPLAY_FORM: Val = Map(&[
    (
        "access",
        Map(&[
            ("#type", Str("checkbox")),
            (
                "#title",
                Map(&[
                    ("$t", Str("Validate user has access to the %name")),
                    (
                        "$args",
                        Map(&[("%name", Map(&[("$t", Str("Entity view display"))]))]),
                    ),
                ]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.access"))])),
        ]),
    ),
    (
        "operation",
        Map(&[
            ("#type", Str("radios")),
            ("#title", Map(&[("$t", Str("Access operation to check"))])),
            (
                "#options",
                Map(&[
                    ("view", Map(&[("$t", Str("View"))])),
                    ("update", Map(&[("$t", Str("Edit"))])),
                    ("delete", Map(&[("$t", Str("Delete"))])),
                ]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.operation"))])),
            (
                "#states",
                Map(&[(
                    "visible",
                    Map(&[(
                        ":input[name=\"options[validate][options][entity---entity_view_display][access]\"]",
                        Map(&[("checked", Bool(true))]),
                    )]),
                )]),
            ),
        ]),
    ),
    (
        "multiple",
        Map(&[
            ("#type", Str("radios")),
            ("#title", Map(&[("$t", Str("Multiple arguments"))])),
            (
                "#options",
                List(&[
                    Map(&[
                        ("$t", Str("Single ID")),
                        (
                            "$args",
                            Map(&[("%type", Map(&[("$t", Str("Entity view display"))]))]),
                        ),
                    ]),
                    Map(&[
                        ("$t", Str("One or more IDs separated by , or +")),
                        (
                            "$args",
                            Map(&[("%type", Map(&[("$t", Str("Entity view display"))]))]),
                        ),
                    ]),
                ]),
            ),
            ("#default_value", Map(&[("$str", Str("opt.multiple"))])),
        ]),
    ),
]);

const PLUGINS_ARGUMENT_VALIDATOR_ENTITY_ENTITY_FORM_MODE_DEFAULTS: Val = Map(&[
    ("bundles", List(&[])),
    ("access", Bool(false)),
    ("operation", Str("view")),
    ("multiple", Bool(false)),
]);

const PLUGINS_ARGUMENT_VALIDATOR_ENTITY_ENTITY_FORM_MODE_FORM: Val = Map(&[
    (
        "access",
        Map(&[
            ("#type", Str("checkbox")),
            (
                "#title",
                Map(&[
                    ("$t", Str("Validate user has access to the %name")),
                    ("$args", Map(&[("%name", Map(&[("$t", Str("Form mode"))]))])),
                ]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.access"))])),
        ]),
    ),
    (
        "operation",
        Map(&[
            ("#type", Str("radios")),
            ("#title", Map(&[("$t", Str("Access operation to check"))])),
            (
                "#options",
                Map(&[
                    ("view", Map(&[("$t", Str("View"))])),
                    ("update", Map(&[("$t", Str("Edit"))])),
                    ("delete", Map(&[("$t", Str("Delete"))])),
                ]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.operation"))])),
            (
                "#states",
                Map(&[(
                    "visible",
                    Map(&[(
                        ":input[name=\"options[validate][options][entity---entity_form_mode][access]\"]",
                        Map(&[("checked", Bool(true))]),
                    )]),
                )]),
            ),
        ]),
    ),
    (
        "multiple",
        Map(&[
            ("#type", Str("radios")),
            ("#title", Map(&[("$t", Str("Multiple arguments"))])),
            (
                "#options",
                List(&[
                    Map(&[
                        ("$t", Str("Single ID")),
                        ("$args", Map(&[("%type", Map(&[("$t", Str("Form mode"))]))])),
                    ]),
                    Map(&[
                        ("$t", Str("One or more IDs separated by , or +")),
                        ("$args", Map(&[("%type", Map(&[("$t", Str("Form mode"))]))])),
                    ]),
                ]),
            ),
            ("#default_value", Map(&[("$str", Str("opt.multiple"))])),
        ]),
    ),
]);

const PLUGINS_ARGUMENT_VALIDATOR_ENTITY_DATE_FORMAT_DEFAULTS: Val = Map(&[
    ("bundles", List(&[])),
    ("access", Bool(false)),
    ("operation", Str("view")),
    ("multiple", Bool(false)),
]);

const PLUGINS_ARGUMENT_VALIDATOR_ENTITY_DATE_FORMAT_FORM: Val = Map(&[
    (
        "access",
        Map(&[
            ("#type", Str("checkbox")),
            (
                "#title",
                Map(&[
                    ("$t", Str("Validate user has access to the %name")),
                    (
                        "$args",
                        Map(&[("%name", Map(&[("$t", Str("Date format"))]))]),
                    ),
                ]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.access"))])),
        ]),
    ),
    (
        "operation",
        Map(&[
            ("#type", Str("radios")),
            ("#title", Map(&[("$t", Str("Access operation to check"))])),
            (
                "#options",
                Map(&[
                    ("view", Map(&[("$t", Str("View"))])),
                    ("update", Map(&[("$t", Str("Edit"))])),
                    ("delete", Map(&[("$t", Str("Delete"))])),
                ]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.operation"))])),
            (
                "#states",
                Map(&[(
                    "visible",
                    Map(&[(
                        ":input[name=\"options[validate][options][entity---date_format][access]\"]",
                        Map(&[("checked", Bool(true))]),
                    )]),
                )]),
            ),
        ]),
    ),
    (
        "multiple",
        Map(&[
            ("#type", Str("radios")),
            ("#title", Map(&[("$t", Str("Multiple arguments"))])),
            (
                "#options",
                List(&[
                    Map(&[
                        ("$t", Str("Single ID")),
                        (
                            "$args",
                            Map(&[("%type", Map(&[("$t", Str("Date format"))]))]),
                        ),
                    ]),
                    Map(&[
                        ("$t", Str("One or more IDs separated by , or +")),
                        (
                            "$args",
                            Map(&[("%type", Map(&[("$t", Str("Date format"))]))]),
                        ),
                    ]),
                ]),
            ),
            ("#default_value", Map(&[("$str", Str("opt.multiple"))])),
        ]),
    ),
]);

const PLUGINS_STYLE_UNFORMATTED_SUMMARY_DEFAULTS: Val = Map(&[
    ("grouping", List(&[])),
    ("uses_fields", Bool(false)),
    ("base_path", Str("")),
    ("count", Bool(true)),
    ("override", Bool(false)),
    ("items_per_page", Int(25)),
    ("inline", Bool(false)),
    ("separator", Str("")),
]);

const PLUGINS_STYLE_UNFORMATTED_SUMMARY_FORM: Val = Map(&[
    (
        "base_path",
        Map(&[
            ("#type", Str("textfield")),
            ("#title", Map(&[("$t", Str("Base path"))])),
            ("#default_value", Map(&[("$v", Str("opt.base_path"))])),
            (
                "#description",
                Map(&[(
                    "$t",
                    Str(
                        "Define the base path for links in this summary\n        view, i.e. http://example.com/<strong>your_view_path/archive</strong>.\n        Do not include beginning and ending forward slash. If this value\n        is empty, views will use the first path found as the base path,\n        in page displays, or / if no path could be found.",
                    ),
                )]),
            ),
        ]),
    ),
    (
        "count",
        Map(&[
            ("#type", Str("checkbox")),
            ("#default_value", Map(&[("$v", Str("opt.count"))])),
            (
                "#title",
                Map(&[("$t", Str("Display record count with link"))]),
            ),
        ]),
    ),
    (
        "override",
        Map(&[
            ("#type", Str("checkbox")),
            ("#default_value", Map(&[("$v", Str("opt.override"))])),
            (
                "#title",
                Map(&[("$t", Str("Override number of items to display"))]),
            ),
        ]),
    ),
    (
        "items_per_page",
        Map(&[
            ("#type", Str("textfield")),
            ("#title", Map(&[("$t", Str("Items to display"))])),
            ("#default_value", Map(&[("$v", Str("opt.items_per_page"))])),
            (
                "#states",
                Map(&[(
                    "visible",
                    Map(&[(
                        ":input[name=\"options[summary][options][unformatted_summary][override]\"]",
                        Map(&[("checked", Bool(true))]),
                    )]),
                )]),
            ),
        ]),
    ),
    (
        "inline",
        Map(&[
            ("#type", Str("checkbox")),
            ("#default_value", Map(&[("$v", Str("opt.inline"))])),
            ("#title", Map(&[("$t", Str("Display items inline"))])),
        ]),
    ),
    (
        "separator",
        Map(&[
            ("#type", Str("textfield")),
            ("#title", Map(&[("$t", Str("Separator"))])),
            ("#default_value", Map(&[("$v", Str("opt.separator"))])),
        ]),
    ),
]);

const PLUGINS_STYLE_DEFAULT_SUMMARY_DEFAULTS: Val = Map(&[
    ("grouping", List(&[])),
    ("uses_fields", Bool(false)),
    ("base_path", Str("")),
    ("count", Bool(true)),
    ("override", Bool(false)),
    ("items_per_page", Int(25)),
]);

const PLUGINS_STYLE_DEFAULT_SUMMARY_FORM: Val = Map(&[
    (
        "base_path",
        Map(&[
            ("#type", Str("textfield")),
            ("#title", Map(&[("$t", Str("Base path"))])),
            ("#default_value", Map(&[("$v", Str("opt.base_path"))])),
            (
                "#description",
                Map(&[(
                    "$t",
                    Str(
                        "Define the base path for links in this summary\n        view, i.e. http://example.com/<strong>your_view_path/archive</strong>.\n        Do not include beginning and ending forward slash. If this value\n        is empty, views will use the first path found as the base path,\n        in page displays, or / if no path could be found.",
                    ),
                )]),
            ),
        ]),
    ),
    (
        "count",
        Map(&[
            ("#type", Str("checkbox")),
            ("#default_value", Map(&[("$v", Str("opt.count"))])),
            (
                "#title",
                Map(&[("$t", Str("Display record count with link"))]),
            ),
        ]),
    ),
    (
        "override",
        Map(&[
            ("#type", Str("checkbox")),
            ("#default_value", Map(&[("$v", Str("opt.override"))])),
            (
                "#title",
                Map(&[("$t", Str("Override number of items to display"))]),
            ),
        ]),
    ),
    (
        "items_per_page",
        Map(&[
            ("#type", Str("textfield")),
            ("#title", Map(&[("$t", Str("Items to display"))])),
            ("#default_value", Map(&[("$v", Str("opt.items_per_page"))])),
            (
                "#states",
                Map(&[(
                    "visible",
                    Map(&[(
                        ":input[name=\"options[summary][options][default_summary][override]\"]",
                        Map(&[("checked", Bool(true))]),
                    )]),
                )]),
            ),
        ]),
    ),
]);

/// The options after `validate` of `StringArgument::buildOptionsForm()`
/// (without `break_phrase`, which `node_nid`'s form has), drafted from the dump of `tests/fixtures/
/// options_forms.php`.
pub(crate) static STRING_ARGUMENT_TAIL: Val = Map(&[
    (
        "glossary",
        Map(&[
            ("#type", Str("checkbox")),
            ("#title", Map(&[("$t", Str("Glossary mode"))])),
            (
                "#description",
                Map(&[(
                    "$t",
                    Str(
                        "Glossary mode applies a limit to the number of characters used in the filter value, which allows the summary view to act as a glossary.",
                    ),
                )]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.glossary"))])),
            ("#group", Str("options][more")),
        ]),
    ),
    (
        "limit",
        Map(&[
            ("#type", Str("textfield")),
            ("#title", Map(&[("$t", Str("Character limit"))])),
            (
                "#description",
                Map(&[(
                    "$t",
                    Str(
                        "How many characters of the filter value to filter against. If set to 1, all fields starting with the first letter in the filter value would be matched.",
                    ),
                )]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.limit"))])),
            (
                "#states",
                Map(&[(
                    "visible",
                    Map(&[(
                        ":input[name=\"options[glossary]\"]",
                        Map(&[("checked", Bool(true))]),
                    )]),
                )]),
            ),
            ("#group", Str("options][more")),
        ]),
    ),
    ("case", STRING_ARGUMENT_CASE),
    ("path_case", STRING_ARGUMENT_PATH_CASE),
    (
        "transform_dash",
        Map(&[
            ("#type", Str("checkbox")),
            (
                "#title",
                Map(&[("$t", Str("Transform spaces to dashes in URL"))]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.transform_dash"))])),
            ("#group", Str("options][more")),
        ]),
    ),
]);

/// The case options of `StringArgument`.
const STRING_ARGUMENT_CASE_OPTIONS: Val = Map(&[
    ("none", Map(&[("$t", Str("No transform"))])),
    ("upper", Map(&[("$t", Str("Upper case"))])),
    ("lower", Map(&[("$t", Str("Lower case"))])),
    ("ucfirst", Map(&[("$t", Str("Capitalize first letter"))])),
    ("ucwords", Map(&[("$t", Str("Capitalize each word"))])),
]);

const STRING_ARGUMENT_CASE: Val = Map(&[
    ("#type", Str("select")),
    ("#title", Map(&[("$t", Str("Case"))])),
    (
        "#description",
        Map(&[(
            "$t",
            Str(
                "When printing the title and summary, how to transform the case of the filter value.",
            ),
        )]),
    ),
    ("#options", STRING_ARGUMENT_CASE_OPTIONS),
    ("#default_value", Map(&[("$v", Str("opt.case"))])),
    ("#group", Str("options][more")),
]);

const STRING_ARGUMENT_PATH_CASE: Val = Map(&[
    ("#type", Str("select")),
    ("#title", Map(&[("$t", Str("Case in path"))])),
    (
        "#description",
        Map(&[(
            "$t",
            Str(
                "When printing URL paths, how to transform the case of the filter value. Do not use this unless with Postgres as it uses case sensitive comparisons.",
            ),
        )]),
    ),
    ("#options", STRING_ARGUMENT_CASE_OPTIONS),
    ("#default_value", Map(&[("$v", Str("opt.path_case"))])),
    ("#group", Str("options][more")),
]);
/// The options of `ManyToOne::buildOptionsForm()` and
/// `ManyToOneHelper::buildOptionsForm()` after `break_phrase` (`tests/fixtures/argument_variants.json`).
pub(crate) static MANY_TO_ONE_ARGUMENT_TAIL: Val = Map(&[
    (
        "add_table",
        Map(&[
            ("#type", Str("checkbox")),
            (
                "#title",
                Map(&[("$t", Str("Allow multiple filter values to work together"))]),
            ),
            (
                "#description",
                Map(&[(
                    "$t",
                    Str(
                        "If selected, multiple instances of this filter can work together, as though multiple values were supplied to the same filter. This setting is not compatible with the \"Reduce duplicates\" setting.",
                    ),
                )]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.add_table"))])),
            ("#group", Str("options][more")),
        ]),
    ),
    (
        "require_value",
        Map(&[
            ("#type", Str("checkbox")),
            (
                "#title",
                Map(&[("$t", Str("Do not display items with no value in summary"))]),
            ),
            ("#default_value", Map(&[("$v", Str("opt.require_value"))])),
            ("#group", Str("options][more")),
        ]),
    ),
    (
        "reduce_duplicates",
        Map(&[
            ("#type", Str("checkbox")),
            ("#title", Map(&[("$t", Str("Reduce duplicates"))])),
            (
                "#description",
                Map(&[(
                    "$t",
                    Str(
                        "This filter can cause items that have more than one of the selected options to appear as duplicate results. If this filter causes duplicate results to occur, this checkbox can reduce those duplicates; however, the more terms it has to search for, the less performant the query will be, so use this with caution. Shouldn't be set on single-value fields, as it may cause values to disappear from display, if used on an incompatible field.",
                    ),
                )]),
            ),
            (
                "#default_value",
                Map(&[("$v", Str("opt.reduce_duplicates"))]),
            ),
            ("#weight", Int(4)),
        ]),
    ),
]);
